//! `task-sources` at the CLI boundary: what a worker reads about a task's words and its opener's
//! terminal, and the member skill's lines that page that terminal.
use super::*;

/// The prompt store as the real prompt hook creates it: `session` types `text` now, after any task
/// the test has opened.
fn hook(state: &std::path::Path, session: &str, text: &str) {
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["conversations", "context-hook", "codex"])
        .current_dir(state)
        .env("XDG_STATE_HOME", state)
        .env("HOME", state)
        .env_remove("AC_CONTEXT_GOAL")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let event = json!({"hook_event_name":"UserPromptSubmit","session_id":session,"turn_id":"t","prompt":text});
    std::io::Write::write_all(
        &mut child.stdin.take().unwrap(),
        event.to_string().as_bytes(),
    )
    .unwrap();
    assert!(child.wait().unwrap().success());
}

fn store(state: &std::path::Path) -> rusqlite::Connection {
    rusqlite::Connection::open(state.join("agent-company/codex-inputs.sqlite3")).unwrap()
}

/// Rows at chosen times, numbered from 1, in the hook's own store; the hook stamps only the present.
fn inputs_db(state: &std::path::Path, rows: &[(&str, &str, i64)]) {
    hook(state, "fixture-store", "creates the store");
    let db = store(state);
    db.execute("DELETE FROM input_event", []).unwrap();
    for (session, text, at) in rows {
        db.execute(
            "INSERT INTO input_event(session,turn,text,checkout,at) VALUES (?1,'t',?2,'/repo',?3)",
            rusqlite::params![session, text, at],
        )
        .unwrap();
    }
}

fn task_sources(w: &Workspace, state: &std::path::Path, task: &str) -> Value {
    super::super::success(
        std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
            .env("XDG_STATE_HOME", state)
            .args(["workspace", "task-sources"])
            .arg(&w.endpoint)
            .arg(w.credential("worker-b"))
            .arg(task)
            .output()
            .unwrap(),
    )
}

#[test]
fn verified_words_and_their_source_survive_a_terminal_that_cannot_be_resolved() {
    let w = Workspace::new();
    let request = "Conversation-first request with no main bound.";
    let thread = w.apply(
        "intent",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":request,"session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    let mission = w.apply("goal", "commander", interpret(&w, &thread))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let unrouted =
        w.apply("unrouted", "commander", work(&w, &thread, &mission))["result"]["object"]
            .as_str()
            .unwrap()
            .to_owned();
    let mut routed = work(&w, &thread, &mission);
    routed["session"] = json!("worker-b");
    let routed = w.apply("routed", "commander", routed)["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    // The worker now holding the task has its own captured prompt; it is not the opener's.
    let state = tempfile::tempdir().unwrap();
    inputs_db(
        state.path(),
        &[("fixture-worker-b", "the worker's own prompt", 1)],
    );
    for task in [&unrouted, &routed] {
        let v = task_sources(&w, state.path(), task);
        assert_eq!(v["origin"]["words"], "verified", "{task}");
        assert_eq!(v["work_source"]["state"], "verified");
        assert_eq!(v["work_source"]["task"], *task);
        assert_eq!(v["work_source"]["thread"], thread);
        assert_eq!(
            v["work_source"]["messages"][0]["content"][0]["text"],
            request
        );
        assert_eq!(v["session"], "commander");
        assert!(v["provider_session"].is_null());
        assert_eq!(v["nearest_captured_input"]["state"], "unknown");
        assert_eq!(v["nearest_captured_input"]["cause"], "opener_not_found");
        assert!(v["nearest_captured_input"].get("text").is_none());
        assert_eq!(v["origin"]["later"]["terminal"]["state"], "unknown");
        assert!(v.get("state").is_none() && v.get("cause").is_none());
    }
}

#[test]
fn a_task_read_keeps_its_conversation_and_sources_without_another_tasks_records() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let other = w.apply(
        "other-matter",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"UNRELATED-TASK-BODY","session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply(
        "task-note",
        "worker-a",
        json!({"operation":"comment","thread":task,"body":"TASK-SPECIFIC-CORRECTION"}),
    );
    w.apply(
        "other-note",
        "worker-a",
        json!({"operation":"comment","thread":other,"body":"UNRELATED-COMMENT-BODY"}),
    );
    let referenced = w.apply(
        "reference-thread",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"REFERENCED-THREAD-MESSAGE","session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE tasks SET document=json_set(document,'$.reference',?1) WHERE id=?2",
        rusqlite::params![format!("ac:thread:{referenced}"), task],
    )
    .unwrap();
    let mut affecting = question(&w, &other, "worker-b");
    affecting["body"] = json!("QUESTION-AFFECTING-THE-TASK");
    affecting["affects"] = json!([{"kind":"task","id":task}]);
    w.apply("task-affects", "worker-a", affecting);
    let unrelated_task = w.apply(
        "other-task",
        "commander",
        json!({"operation":"open","title":"A second task","body":"SECOND-TASK-BODY","requirements":"Stay separate.","session":"worker-b","consumer":"worker-a"}),
    )["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let read = |command: &str| {
        let mut process = std::process::Command::new(env!("CARGO_BIN_EXE_ac"));
        process
            .args(["workspace", command, &w.endpoint])
            .arg(w.credential("worker-b"));
        if command == "task" {
            process.arg(&task);
        }
        process.output().unwrap()
    };
    let task_output = read("task");
    let full_output = read("show");
    let focused: Value = super::super::success(task_output.clone());
    let full: Value = serde_json::from_slice(&full_output.stdout).unwrap();
    assert!(task_output.stdout.len() < full_output.stdout.len());
    assert_eq!(
        focused["threads"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|thread| thread["target"] == json!({"kind":"task","id":task}))
            .count(),
        1
    );
    assert!(
        focused["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["id"] == task)
    );
    assert!(
        focused["comments"]
            .as_array()
            .unwrap()
            .iter()
            .all(|comment| {
                comment["thread"] == task
                    || comment["thread"] == main
                    || comment["thread"] == referenced
            })
    );
    let mut selected = focused.clone();
    selected.as_object_mut().unwrap().remove("main_brief");
    assert!(selected.to_string().contains("TASK-SPECIFIC-CORRECTION"));
    assert!(selected.to_string().contains("REFERENCED-THREAD-MESSAGE"));
    assert!(!selected.to_string().contains("UNRELATED-TASK-BODY"));
    assert!(!selected.to_string().contains("UNRELATED-COMMENT-BODY"));
    for (key, value) in selected.as_object().unwrap() {
        assert!(
            !value.to_string().contains(&unrelated_task),
            "unrelated task leaked through {key}"
        );
    }
    assert!(
        focused["questions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|question| question["body"] == "QUESTION-AFFECTING-THE-TASK")
    );
    assert_eq!(focused["main_brief"], full["main_brief"]);
    assert!(
        focused["interpretations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["object"] == task)
    );
    assert!(
        task_sources(&w, tempfile::tempdir().unwrap().path(), &task)["origin"]["words"]
            == "verified"
    );
    let commander = super::super::success(
        std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "task", &w.endpoint])
            .arg(w.credential("commander"))
            .arg(&task)
            .output()
            .unwrap(),
    );
    assert_eq!(commander["journal"]["tasks"][0]["id"], task);
}

#[test]
fn a_look_read_keeps_board_rows_without_the_record_bodies_it_omits() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    w.apply(
        "hidden-record",
        "worker-a",
        json!({"operation":"comment","thread":task,"body":"BODY-OMITTED-BY-LOOK"}),
    );
    let key = fs::read_to_string(w.credential("commander")).unwrap();
    let agent: ureq::Agent = ureq::Agent::config_builder().build().into();
    let read = |look: bool| {
        let mut request = agent
            .get(format!("{}/api/state", w.endpoint))
            .header("authorization", format!("Bearer {}", key.trim()))
            .header("accept-encoding", "identity");
        if look {
            request = request.header("ac-view", "look");
        }
        let mut response = request.call().unwrap();
        let body = response.body_mut().read_to_string().unwrap();
        (body.clone(), serde_json::from_str::<Value>(&body).unwrap())
    };
    let (body, view) = read(true);
    let (_, full) = read(false);
    assert!(
        view["threads"]
            .as_array()
            .unwrap()
            .iter()
            .any(|thread| thread["target"] == json!({"kind":"task","id":task}))
    );
    assert!(
        view["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["id"] == task)
    );
    assert!(view.get("comments").is_none());
    assert!(view.get("wiki").is_none());
    assert!(!body.contains("BODY-OMITTED-BY-LOOK"));
    // Every field board_lines reads must survive the projection unchanged. In particular this
    // keeps active worker and thread counts from silently becoming zero.
    for (key, value) in view.as_object().unwrap() {
        if key == "idle_offer" {
            let mut value = value.clone();
            let mut full_value = full[key].clone();
            value["observed_at"] = Value::Null;
            full_value["observed_at"] = Value::Null;
            assert_eq!(value, full_value, "{key}");
        } else if key == "journal" {
            assert_eq!(value["tasks"], full["journal"]["tasks"], "journal.tasks");
        } else if key == "main_brief" {
            for field in ["main_session", "possible_answers"] {
                assert_eq!(value[field], full["main_brief"][field], "{field}");
            }
        } else {
            assert_eq!(value, &full[key], "{key}");
        }
    }
}

/// A command line from the member skill: the first line, or inline code span, holding `marker`.
fn skill_command(marker: &str) -> String {
    let skill = include_str!("../../../../../.agents/skills/member/SKILL.md");
    let at = skill
        .find(marker)
        .expect("the member skill names the command");
    let line_start = skill[..at].rfind('\n').map_or(0, |i| i + 1);
    let line = &skill[line_start..];
    let line = &line[..line.find('\n').unwrap_or(line.len())];
    match line.find('`') {
        Some(_) if !line.starts_with("AC ") => {
            let local = at - line_start;
            let open = line[..local].rfind('`').unwrap() + 1;
            let close = local + line[local..].find('`').unwrap();
            line[open..close].to_owned()
        }
        _ => line.to_owned(),
    }
}

/// Run a skill command line the way a POSIX shell would split it, without a shell: quoted words
/// stay whole, unquoted `|` joins stages, `#` starts a comment, and the skill's placeholder words
/// take the given values.
fn run_skill_command(line: &str, values: &[(&str, &str)], state: &std::path::Path) -> Vec<u8> {
    let mut stages: Vec<Vec<String>> = vec![vec![]];
    let (mut word, mut quoted, mut chars) = (String::new(), false, line.chars().peekable());
    let finish = |word: &mut String, quoted: &mut bool, stages: &mut Vec<Vec<String>>| {
        if !word.is_empty() || *quoted {
            let value = values
                .iter()
                .find(|(name, _)| !*quoted && name == word)
                .map_or_else(|| word.clone(), |(_, v)| (*v).to_owned());
            stages.last_mut().unwrap().push(value);
        }
        word.clear();
        *quoted = false;
    };
    while let Some(c) = chars.next() {
        match c {
            '\'' | '"' => {
                quoted = true;
                for inner in chars.by_ref() {
                    if inner == c {
                        break;
                    }
                    word.push(inner);
                }
            }
            '#' if word.is_empty() && !quoted => break,
            '|' => {
                finish(&mut word, &mut quoted, &mut stages);
                stages.push(vec![]);
            }
            c if c.is_whitespace() => finish(&mut word, &mut quoted, &mut stages),
            c => word.push(c),
        }
    }
    finish(&mut word, &mut quoted, &mut stages);
    let mut input: Option<std::process::ChildStdout> = None;
    let mut children = vec![];
    for stage in &stages {
        let mut command = std::process::Command::new(&stage[0]);
        command
            .args(&stage[1..])
            .env("XDG_STATE_HOME", state)
            .stdout(std::process::Stdio::piped());
        if let Some(previous) = input.take() {
            command.stdin(previous);
        }
        let mut child = command.spawn().unwrap();
        input = child.stdout.take();
        children.push(child);
    }
    let mut out = Vec::new();
    std::io::Read::read_to_end(&mut input.unwrap(), &mut out).unwrap();
    for mut child in children {
        assert!(child.wait().unwrap().success(), "{line}");
    }
    out
}

fn page(out: &[u8], line: &str) -> Value {
    serde_json::from_slice(out).unwrap_or_else(|e| panic!("{line}: {e}"))
}

fn excerpts(page: &Value) -> Vec<&str> {
    page["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["excerpt"].as_str().unwrap())
        .collect()
}

/// A workspace whose second enrolled session, not main, opens a task from a terminal with
/// `provider` as its ID: registration asks only for a nonblank ID, while main's must also name a
/// hook marker.
fn opened_from(provider: &str) -> (Workspace, String) {
    let mut w = Workspace::empty();
    w.start();
    for (id, native) in [("worker-a", "fixture-worker-a"), ("worker-b", provider)] {
        w.apply(id,"commander",json!({"operation":"register","session":id,"engine":"codex","provider_session":native,"label":id}));
        assert!(
            std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["workspace", "key"])
                .arg(&w.store)
                .arg(id)
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    assert!(!start(&w).is_empty());
    w.apply("grant-b","commander",json!({"operation":"grant","session":"worker-b","scope":{"kind":"company"},"capabilities":["create","work"],"source":w.show()["comments"][0]["source"],"reason":"Fixture opener"}));
    let task = w.apply("opened","worker-b",json!({"operation":"open","title":"Odd provider","body":"Opened from a session whose provider ID needs quoting.","requirements":"Page its terminal.","session":null,"consumer":"worker-a"}))["result"]["object"].as_str().unwrap().to_owned();
    (w, task)
}

fn skill_values<'a>(w: &'a Workspace, key: &'a str, task: &'a str) -> [(&'a str, &'a str); 5] {
    [
        ("AC", env!("CARGO_BIN_EXE_ac")),
        ("ENDPOINT", w.endpoint.as_str()),
        ("KEY", key),
        ("TASK", task),
        ("NEXT", "2"),
    ]
}

#[test]
fn the_member_skill_lines_page_terminal_input_of_any_provider_id_whole() {
    let provider = "-x 'a b $HOME;\"\nz";
    let (w, task) = opened_from(provider);
    let state = tempfile::tempdir().unwrap();
    inputs_db(
        state.path(),
        &[
            (provider, "before the task", 1),
            (provider, "after the task", 4_102_444_800),
            ("-x", "a split argument", 4_102_444_800),
            (provider, "later still", 4_102_444_801),
        ],
    );
    let v = task_sources(&w, state.path(), &task);
    // The opener, not the conversation's current route.
    assert_eq!(v["session"], "worker-b");
    let terminal = &v["origin"]["later"]["terminal"];
    assert_eq!(terminal["captured_after_open"], 2);
    assert_eq!(terminal["read"], json!([provider, "1"]));
    let key = w.credential("worker-b");
    let values = skill_values(&w, key.to_str().unwrap(), &task);
    let first = skill_command(".origin.later.terminal.read // empty");
    let page_one = page(&run_skill_command(&first, &values, state.path()), &first);
    assert_eq!(page_one["session"], provider, "{first}");
    assert_eq!(excerpts(&page_one), ["after the task", "later still"]);
    let next = skill_command("--arg n NEXT");
    let page_two = page(&run_skill_command(&next, &values, state.path()), &next);
    assert_eq!(page_two["session"], provider, "{next}");
    assert_eq!(excerpts(&page_two), ["later still"]);
}

#[test]
fn an_id_that_cannot_pass_as_one_argument_offers_no_reader_and_keeps_every_other_field() {
    let provider = "x\0conversations";
    let (w, task) = opened_from(provider);
    let state = tempfile::tempdir().unwrap();
    inputs_db(
        state.path(),
        &[
            (provider, "before the task", 1),
            (provider, "after the task", 4_102_444_800),
            ("x", "a split argument", 4_102_444_800),
        ],
    );
    let v = task_sources(&w, state.path(), &task);
    let terminal = &v["origin"]["later"]["terminal"];
    assert_eq!(terminal["captured_after_open"], 1);
    assert!(terminal.get("read").is_none());
    assert!(terminal["read_unavailable"].is_string());
    assert_eq!(v["nearest_captured_input"]["text"], "before the task");
    assert_eq!(v["origin"]["kind"], "delegated_open");
    let key = w.credential("worker-b");
    let values = skill_values(&w, key.to_str().unwrap(), &task);
    for marker in [".origin.later.terminal.read // empty", "--arg n NEXT"] {
        let line = skill_command(marker);
        assert!(
            run_skill_command(&line, &values, state.path()).is_empty(),
            "{line}"
        );
    }
}

/// One terminal's prompt store through the task's life, read by `task-sources` before and after
/// each write. The commander opened the task and has no registered terminal, so the terminal read
/// is that of the task's route, fixture-worker-a, as the contract's fallback for an open says; the
/// reader is worker-b. After each write: an input typed after the opening or in its second is never given as the nearest
/// earlier one, an earlier utterance never stands in for a nearest row that cannot be placed, and
/// a store that cannot be read stays unknown.
#[test]
fn an_earlier_or_later_input_never_stands_in_for_the_nearest_one_before_the_opening() {
    let w = Workspace::new();
    w.open();
    let state = tempfile::tempdir().unwrap();
    let path = state.path().join("agent-company/codex-inputs.sqlite3");
    let read = || task_sources(&w, state.path(), "ws-request-task");
    let unknown = |v: &Value, cause: &str| {
        let nearest = &v["nearest_captured_input"];
        assert_eq!(
            (&nearest["state"], &nearest["cause"]),
            (&json!("unknown"), &json!(cause)),
            "{v}"
        );
        assert!(nearest.get("text").is_none(), "{v}");
    };
    let v = read();
    assert_eq!(v["provider_session"], "fixture-worker-a");
    unknown(&v, "read_error");
    // No hook writes this: it stands for a nearest-input read that fails while the count, read
    // next, succeeds. The terminal is then not paged from the first input.
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    store(state.path()).execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, at INTEGER); INSERT INTO input_event(session,at) VALUES ('fixture-worker-a',1),('fixture-worker-a',4102444800);").unwrap();
    let v = read();
    unknown(&v, "read_error");
    let terminal = &v["origin"]["later"]["terminal"];
    assert_eq!(
        (&terminal["state"], &terminal["cause"]),
        (&json!("unknown"), &json!("read_error")),
        "{v}"
    );
    assert!(terminal.get("read").is_none());
    assert_eq!(v["origin"]["words"], "verified");
    // A first write that stopped before creating its table: the missing-table case.
    std::fs::write(&path, b"").unwrap();
    unknown(&read(), "read_error");
    // The reading worker types first; that is not the read terminal.
    hook(state.path(), "fixture-worker-b", "the worker's own prompt");
    unknown(&read(), "hook_absent");
    let db = store(state.path());
    let write = |text: &str, checkout: Option<&str>, at: Option<i64>| {
        db.execute(
            "INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('fixture-worker-a','t',?1,?2,?3)",
            rusqlite::params![text, checkout, at],
        )
        .unwrap();
        db.last_insert_rowid().to_string()
    };
    // An older hook generation's undated row alone, then the route typing after the opening alone,
    // each counts as captured input that cannot be placed before the opening.
    write("undated", None, None);
    unknown(&read(), "at_missing");
    db.execute("DELETE FROM input_event WHERE text = 'undated'", [])
        .unwrap();
    hook(state.path(), "fixture-worker-a", "typed after the opening");
    unknown(&read(), "at_missing");
    write("undated", None, None);
    let v = read();
    unknown(&v, "at_missing");
    let terminal = &v["origin"]["later"]["terminal"];
    assert_eq!(
        (&terminal["captured_after_open"], &terminal["undated"]),
        (&json!(1), &json!(1))
    );
    assert_eq!(terminal["read"], json!(["fixture-worker-a", "0"]));
    assert!(terminal.get("text").is_none());
    assert_eq!(
        (&terminal["authorship"], &terminal["relevance"]),
        (&json!("unknown"), &json!("unknown"))
    );
    // The hook stamps unix seconds, the unit the opening is placed in.
    let opened = v["task_at"].as_i64().unwrap();
    let typed: i64 = db
        .query_row(
            "SELECT at FROM input_event WHERE text = 'typed after the opening'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    assert!((opened..=now).contains(&typed), "{opened} {typed} {now}");
    // Earlier inputs, written at chosen times and out of time order: the latest before the
    // opening second wins over a later-written older one, of a tie the later row whatever its
    // words, and never the reading worker's input of that second.
    write("in the opening second", Some("/repo"), Some(opened));
    write("tie: first", Some("/repo"), Some(opened - 1));
    let nearest_id = write(
        "<task-notification> tie: second, pasted_content",
        Some("/repo"),
        Some(opened - 1),
    );
    write("an older request", Some("/repo"), Some(opened - 2));
    db.execute(
        "INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('fixture-worker-b','t','the worker typed too','/repo',?1)",
        [opened - 1],
    )
    .unwrap();
    let v = read();
    let nearest = &v["nearest_captured_input"];
    assert_eq!(nearest["state"], "ready", "{v}");
    assert_eq!(
        nearest["text"],
        "<task-notification> tie: second, pasted_content"
    );
    assert_eq!(
        (&nearest["authorship"], &nearest["relevance"]),
        (&json!("unknown"), &json!("unknown"))
    );
    let terminal = &v["origin"]["later"]["terminal"];
    assert_eq!(terminal["captured_after_open"], 2);
    assert_eq!(terminal["read"], json!(["fixture-worker-a", nearest_id]));
    // No hook generation writes a time without a checkout; the reader still refuses to put the
    // utterance before such a row in its place.
    let unplaced = write("no checkout", None, Some(opened - 1));
    let v = read();
    unknown(&v, "checkout_missing");
    assert_eq!(
        v["origin"]["later"]["terminal"]["read"],
        json!(["fixture-worker-a", unplaced])
    );
}
