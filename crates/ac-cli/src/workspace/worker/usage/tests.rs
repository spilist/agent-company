use super::*;
use std::{collections::BTreeMap, fs, io::Write};

/// A journal written by real requests, so receipts and grant records carry their own times.
fn journal(root: &Path) -> impl Fn(&str, Value) -> Value + '_ {
    move |key, command| {
        let request =
            serde_json::from_value(json!({"actor":"commander","key":key,"command":command}))
                .unwrap();
        crate::workspace::store::apply(root, &request, "authenticated_workspace").unwrap()
    }
}

fn register(apply: &impl Fn(&str, Value) -> Value, sessions: &[(&str, &str, &str)]) {
    for (id, engine, provider) in sessions {
        apply(
            &format!("register-{id}"),
            json!({"operation":"register","session":id,"engine":engine,"provider_session":provider,"label":id}),
        );
    }
}

fn source(root: &Path) -> Value {
    apply_discuss(root);
    let db = storage::read_database(&root.join("journal.sqlite3")).unwrap();
    let digest: String = db
        .query_row(
            "SELECT digest FROM workspace_comments WHERE id='intent'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    json!({"session":"ac.workspace","event":"intent","snapshot":digest})
}

fn apply_discuss(root: &Path) {
    journal(root)(
        "intent",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Track usage by role.","session":null}),
    );
}

fn grant(apply: &impl Fn(&str, Value) -> Value, source: &Value, session: &str) {
    apply(
        &format!("{session}-grant"),
        json!({"operation":"grant","session":session,"scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Fixture work"}),
    );
}

fn bind(apply: &impl Fn(&str, Value) -> Value, commission: &str, generation: u64, session: &str) {
    apply(
        &format!("bind-{commission}-{session}"),
        json!({"operation":"bind","commission":commission,"generation":generation,"session":session,"reason":"Fixture handoff","evidence":[{"reference":"fixture","observation":"Registered and enrolled."}]}),
    );
}

fn commission(apply: &impl Fn(&str, Value) -> Value, source: &Value, id: &str, sessions: &[&str]) {
    apply(
        id,
        json!({"operation":"commission","role":"main","sessions":sessions,"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Fixture main"}),
    );
}

#[test]
fn account_samples_survive_reopening_and_never_span_a_reset() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let now = machines::now();
    let reset = now / 1000 + 3600;
    let collect = |at: u64, remaining: u64, end: u64| {
        sample(
            root,
            &json!({"accounts":[
                {"provider":"codex","id":"private-one","updated_at":at,"windows":[{"label":"7d","remaining":remaining,"resets_at":end}]},
                {"provider":"codex","id":"private-two","updated_at":at,"windows":[{"label":"7d","remaining":90,"resets_at":null}]},
                {"provider":"claude","id":"private-error","updated_at":at,"error":"failed","windows":[{"label":"7d","remaining":0,"resets_at":end}]}
            ]}),
            now,
        )
    };
    collect(now - 4000, 52, reset)?;
    collect(now - 2000, 50, reset)?;
    collect(now - 2000, 5, reset)?;
    collect(now - 3000, 1, reset + 1)?;
    let rows = weekly(&database(root)?, now - 5000, now)?;
    assert_eq!(rows.len(), 2);
    let second = rows.iter().find(|r| r["used"] == 10.0).unwrap();
    let panel = machines::limits::panel(
        root,
        &json!({"accounts":[
            {"provider":"claude","id":"other"},
            {"provider":"codex","id":"private-two"}
        ]}),
    );
    assert_eq!(panel["accounts"][1]["number"], second["number"]);
    assert!(panel["accounts"][0]["number"].is_null());
    assert!(!json!(rows).to_string().contains("private"));
    assert!(rows.iter().any(|r| r["used"] == 50.0 && r["delta"] == 2.0));
    assert!(
        rows.iter()
            .any(|r| r["used"] == 10.0 && r["delta"].is_null())
    );
    collect(now, 99, reset + 604800)?;
    assert!(
        weekly(&database(root)?, now - 5000, now)?
            .iter()
            .all(|r| r["delta"].is_null())
    );
    Ok(())
}

#[test]
fn registered_sources_replay_and_partial_tail() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let apply = journal(root);
    register(
        &apply,
        &[
            ("leader", "codex", "parent"),
            ("copy", "codex", "parent"),
            ("registered", "codex", "child"),
            ("worker", "claude", "worker"),
            ("remote", "claude", "absent"),
            ("other", "opencode", "open"),
        ],
    );
    let source = source(root);
    commission(&apply, &source, "main", &["leader", "copy"]);
    bind(&apply, "main", 0, "leader");
    grant(&apply, &source, "worker");
    grant(&apply, &source, "registered");
    std::thread::sleep(std::time::Duration::from_millis(5));
    fs::create_dir(root.join(".codex"))?;
    let threads = storage::database(&root.join(".codex/state_5.sqlite"))?;
    threads.execute_batch(
        "CREATE TABLE threads(id,rollout_path);
      CREATE TABLE thread_spawn_edges(parent_thread_id,child_thread_id);
      INSERT INTO thread_spawn_edges VALUES ('parent','child');",
    )?;
    let stamp =
        time::OffsetDateTime::now_utc().format(&time::format_description::well_known::Rfc3339)?;
    let count = |input: u64| json!({"timestamp":stamp,"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":input,"cached_input_tokens":60,"cache_write_input_tokens":10,"output_tokens":7}}}});
    for id in ["parent", "child"] {
        let path = root.join(id);
        threads.execute(
            "INSERT INTO threads VALUES(?,?)",
            params![id, path.to_str()],
        )?;
        fs::write(
            path,
            format!(
                "{}\n{}\n{}\n",
                json!({"type":"session_meta","payload":{"id":id,"model_provider":"openai"}}),
                json!({"type":"turn_context","payload":{"model":"a"}}),
                count(100)
            ),
        )?;
    }
    let project = root.join(".claude/projects/test");
    fs::create_dir_all(&project)?;
    let claude = |output: u64| json!({"timestamp":stamp,"sessionId":"worker","requestId":"private","type":"assistant","message":{"id":"private","content":"private","model":"b","usage":{"input_tokens":2,"cache_read_input_tokens":5,"cache_creation_input_tokens":3,"output_tokens":output}}});
    fs::write(
        project.join("worker.jsonl"),
        format!("{}\n{}\n", claude(1), claude(9)),
    )?;
    let open = root.join(".local/share/opencode");
    fs::create_dir_all(&open)?;
    let messages = storage::database(&open.join("opencode.db"))?;
    messages.execute_batch("CREATE TABLE session(id,parent_id);INSERT INTO session VALUES('open',NULL); CREATE TABLE message(id,session_id,time_updated,data);")?;
    messages.execute("INSERT INTO message VALUES('private','open',?,?)",params![machines::now() as i64,json!({"role":"assistant","providerID":"test","modelID":"c","tokens":{"input":3,"output":4}}).to_string()])?;
    let read = || summarize(root, root, 24);
    let initial = read()?;
    assert_eq!(initial["coverage"]["claude"], json!([2, 1, 0]));
    assert!(!initial.to_string().contains("private"));
    let mut log = fs::OpenOptions::new()
        .append(true)
        .open(root.join("parent"))?;
    write!(
        log,
        "{}\n{}\n{}\n{}",
        count(140),
        count(100),
        count(140),
        count(150)
    )?;
    let current = read()?;
    let groups = current["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 4);
    let role = |name: &str| groups.iter().find(|g| g["role"] == name).unwrap();
    assert_eq!(role("main")["input"], 70);
    assert_eq!(role("main")["noncached"], 80);
    assert_eq!(role("subagent")["input"], 30);
    assert_eq!(role("subagent")["owner"], "main");
    assert_eq!(role("worker")["output"], 9);
    assert_eq!(role("worker")["noncached"], 5);
    assert!(role("unknown")["write"].is_null());
    assert_eq!(read()?["groups"], current["groups"]);
    writeln!(log)?;
    assert_eq!(read()?["groups"][0]["input"], 80);
    let mut bad = count(160);
    bad["timestamp"] = json!("invalid");
    writeln!(log, "{bad}")?;
    assert_eq!(read()?["groups"][0]["input"], 80);
    writeln!(
        log,
        "{}\n{}\ninvalid\n{}\n{}",
        count(180),
        count(182),
        count(190),
        count(193)
    )?;
    assert_eq!(read()?["groups"][0]["input"], 85);
    Ok(())
}

#[test]
fn observed_overlord_response_reaches_the_report_without_identifiers() -> Result<()> {
    use std::io::{BufRead, BufReader};
    let root = tempfile::tempdir()?;
    crate::workspace::store::initialize(root.path())?;
    let server = std::net::TcpListener::bind("127.0.0.1:0")?;
    let url = format!("http://{}", server.local_addr()?);
    let now = machines::now();
    let handle = std::thread::spawn(move || {
        for (at, remaining) in [(now - 2000, 52), (now - 1000, 50), (now - 1000, 50)] {
            let (mut stream, _) = server.accept().unwrap();
            let mut input = BufReader::new(&stream).lines();
            assert_eq!(input.next().unwrap().unwrap(), "GET /api/quotas HTTP/1.1");
            for line in input {
                if line.unwrap().is_empty() {
                    break;
                }
            }
            let data=json!({"accounts":[{"provider":"codex","id":"private-account",
                "updated_at":at,"windows":[{"label":"7d","remaining":remaining,"resets_at":now/1000+3600}]}]}).to_string();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                data.len(),
                data
            )
            .unwrap();
        }
    });
    report(root.path(), 24, Some(&url))?;
    let writer = database(root.path())?;
    writer.execute_batch("BEGIN IMMEDIATE")?;
    let saved = report(root.path(), 1, Some(&url))?;
    assert_eq!(saved["refreshBlocked"], true);
    assert_eq!(saved["weekly"][0]["used"], 48.0);
    assert!(saved["weekly"][0]["delta"].is_null());
    writer.execute_batch("ROLLBACK")?;
    let result = report(root.path(), 1, Some(&url))?;
    handle.join().unwrap();
    assert_eq!(result["refreshBlocked"], false);
    assert_eq!(result["weekly"][0]["delta"], 2.0);
    assert!(!result.to_string().contains("private-account"));
    Ok(())
}

/// Roles are the tenure or grant held at each event's time: enrollment alone,
/// a revoked grant and a revoked commission hold none, and a handoff moves Main.
#[test]
fn roles_follow_bindings_and_grants_at_each_event() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let apply = journal(root);
    register(
        &apply,
        &[
            ("a", "claude", "pa"),
            ("a-copy", "claude", "pa"),
            ("b", "claude", "pb"),
            ("c", "claude", "pc"),
            ("d", "claude", "pd"),
        ],
    );
    let source = source(root);
    commission(&apply, &source, "first", &["a", "a-copy", "b", "d"]);
    bind(&apply, "first", 0, "a");
    grant(&apply, &source, "b");
    grant(&apply, &source, "c");
    let project = root.join(".claude/projects/test");
    fs::create_dir_all(project.join("pa/subagents"))?;
    let mut n = 0;
    let mut say = |file: &Path, session: &str, output: u64| -> Result<()> {
        std::thread::sleep(std::time::Duration::from_millis(3));
        n += 1;
        let stamp = time::OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)?;
        let line = json!({"timestamp":stamp,"sessionId":session,"requestId":format!("r{n}"),"type":"assistant",
            "message":{"id":format!("m{n}"),"model":"b","usage":{"input_tokens":0,"output_tokens":output}}});
        let mut log = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(file)?;
        writeln!(log, "{line}")?;
        std::thread::sleep(std::time::Duration::from_millis(3));
        Ok(())
    };
    let log = |p: &str| project.join(format!("{p}.jsonl"));
    say(&log("pa"), "pa", 1)?;
    say(&log("pb"), "pb", 10)?;
    say(&log("pc"), "pc", 100)?;
    say(&log("pd"), "pd", 1000)?;
    say(&project.join("pa/subagents/x.jsonl"), "pa", 10000)?;
    let totals = || -> Result<BTreeMap<(String, String), u64>> {
        let mut out = BTreeMap::new();
        for g in summarize(root, root, 1)?["groups"].as_array().unwrap() {
            *out.entry((
                g["role"].as_str().unwrap().to_owned(),
                g["owner"].as_str().unwrap().to_owned(),
            ))
            .or_default() += g["output"].as_u64().unwrap();
        }
        Ok(out)
    };
    let key = |r: &str, o: &str| (r.to_owned(), o.to_owned());
    assert_eq!(
        totals()?,
        BTreeMap::from([
            (key("main", "main"), 1),
            (key("subagent", "main"), 10000),
            (key("unknown", "unknown"), 1000),
            (key("worker", "worker"), 110),
        ]),
        "the enrolled standby with a work grant is a worker, enrollment alone holds nothing"
    );
    apply(
        "c-revoke",
        json!({"operation":"revoke","grant":"c-grant","reason":"The worker session ended"}),
    );
    bind(&apply, "first", 1, "a-copy");
    say(&log("pa"), "pa", 2)?;
    say(&log("pc"), "pc", 200)?;
    bind(&apply, "first", 2, "b");
    say(&log("pa"), "pa", 4)?;
    say(&log("pb"), "pb", 20)?;
    apply(
        "first-revoke",
        json!({"operation":"revoke_commission","commission":"first","reason":"Replace the holder."}),
    );
    say(&log("pb"), "pb", 40)?;
    let after = totals()?;
    assert_eq!(
        after,
        BTreeMap::from([
            (key("main", "main"), 1 + 2 + 20),
            (key("subagent", "main"), 10000),
            (key("unknown", "unknown"), 1000 + 200 + 4),
            (key("worker", "worker"), 10 + 100 + 40),
        ]),
        "a handoff between sessions of one provider keeps Main, later revocations never relabel earlier use"
    );
    assert_eq!(totals()?, after, "a repeated read classifies the same way");
    Ok(())
}

#[test]
fn stored_roles_restart_with_their_cursors() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let old = storage::database(&dir.path().join("usage.sqlite3"))?;
    old.execute_batch(
        "CREATE TABLE sources(source TEXT PRIMARY KEY, cli TEXT, role TEXT, cursor TEXT);
         CREATE TABLE events(source TEXT, event TEXT, at INTEGER, provider TEXT, model TEXT, input INTEGER,
           read INTEGER, write INTEGER, output INTEGER, noncached INTEGER, PRIMARY KEY(source,event));
         INSERT INTO sources VALUES('s','claude','main','{\"offset\":99}');
         INSERT INTO events VALUES('s','e',1,'p','m',1,0,0,1,1);",
    )?;
    drop(old);
    let db = database(dir.path())?;
    let left: (i64, i64) = db.query_row(
        "SELECT (SELECT count(*) FROM sources),(SELECT count(*) FROM events)",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    assert_eq!(left, (0, 0));
    db.execute("INSERT INTO sources VALUES('s','claude',NULL)", [])?;
    drop(db);
    let count: i64 =
        database(dir.path())?.query_row("SELECT count(*) FROM sources", [], |r| r.get(0))?;
    assert_eq!(count, 1, "a current store is kept");
    Ok(())
}
#[test]
fn nested_children_use_only_the_root_authority_even_on_a_locked_read() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let apply = journal(root);
    register(
        &apply,
        &[
            ("parent", "codex", "a"),
            ("middle", "codex", "z"),
            ("leaf", "codex", "b"),
        ],
    );
    let source = source(root);
    grant(&apply, &source, "middle");
    commission(&apply, &source, "main", &["leaf"]);
    bind(&apply, "main", 0, "leaf");
    fs::create_dir(root.join(".codex"))?;
    let threads = storage::database(&root.join(".codex/state_5.sqlite"))?;
    threads.execute_batch(
        "CREATE TABLE threads(id,rollout_path);
        CREATE TABLE thread_spawn_edges(parent_thread_id,child_thread_id);
        INSERT INTO thread_spawn_edges VALUES ('z','b'),('a','z');",
    )?;
    let event = |input| {
        let stamp = time::OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap();
        json!({"timestamp":stamp,"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":input,"cached_input_tokens":0,"cache_write_input_tokens":0,"output_tokens":0}}}})
    };
    for id in ["z", "b"] {
        let path = root.join(id);
        threads.execute(
            "INSERT INTO threads VALUES(?,?)",
            params![id, path.to_str()],
        )?;
        fs::write(
            path,
            format!(
                "{}\n{}\n",
                json!({"type":"session_meta","payload":{"id":id}}),
                event(10)
            ),
        )?;
    }
    let read = |hours| summarize(root, root, hours);
    let initial = read(24)?;
    let groups = initial["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0]["role"], "subagent");
    assert_eq!(groups[0]["owner"], "unknown");
    assert_eq!(groups[0]["input"], 20);

    std::thread::sleep(std::time::Duration::from_millis(4));
    grant(&apply, &source, "parent");
    let mut log = fs::OpenOptions::new().append(true).open(root.join("b"))?;
    writeln!(log, "{}", event(17))?;
    let warm = read(24)?;
    let writer = database(root)?;
    let cursor = || {
        writer.query_row(
            "SELECT cursor FROM sources WHERE source=?",
            [storage::digest(b"codex\0b")],
            |r| r.get::<_, String>(0),
        )
    };
    let before = cursor()?;
    writer.execute_batch("BEGIN IMMEDIATE")?;
    writeln!(log, "{}", event(22))?;
    let saved = read(1)?;
    assert_eq!(
        saved["at"].as_u64().unwrap() - saved["since"].as_u64().unwrap(),
        3_600_000
    );
    assert_eq!(saved["refreshBlocked"], true);
    assert_eq!(saved["coverage"]["codex"], json!([3, 0, 3]));
    assert_eq!(saved["groups"], warm["groups"]);
    assert_eq!(cursor()?, before);
    // A late correction to the journal must reclassify even a saved reading.
    let db = storage::database(&root.join("journal.sqlite3"))?;
    db.execute(
        "UPDATE workspace_grants SET revoked_at=document->>'recorded_at' WHERE session='parent'",
        [],
    )?;
    assert_eq!(read(1)?["groups"][0]["input"], 27);
    db.execute(
        "UPDATE workspace_grants SET revoked_at=NULL WHERE session='parent'",
        [],
    )?;
    writer.execute_batch("ROLLBACK")?;
    let fresh = read(1)?;
    let groups = fresh["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 2);
    assert!(groups.iter().all(|g| g["role"] == "subagent"));
    assert!(
        groups
            .iter()
            .any(|g| g["owner"] == "unknown" && g["input"] == 20)
    );
    assert!(
        groups
            .iter()
            .any(|g| g["owner"] == "worker" && g["input"] == 12)
    );
    assert_eq!(read(1)?["groups"], fresh["groups"]);
    threads.execute("INSERT INTO thread_spawn_edges VALUES ('other','z')", [])?;
    let conflict = read(1)?;
    let groups = conflict["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0]["role"], "subagent");
    assert_eq!(groups[0]["owner"], "unknown");
    assert_eq!(groups[0]["input"], 32);
    threads.execute(
        "DELETE FROM thread_spawn_edges WHERE parent_thread_id='other'",
        [],
    )?;
    threads.execute("INSERT INTO thread_spawn_edges VALUES ('b','a')", [])?;
    assert_eq!(read(1)?["groups"][0]["owner"], "unknown");
    threads.execute("DROP TABLE thread_spawn_edges", [])?;
    let incomplete = read(1)?;
    assert_eq!(incomplete["groups"][0]["role"], "unknown");
    assert_eq!(incomplete["coverage"]["codex"], json!([3, 1, 2]));
    Ok(())
}
