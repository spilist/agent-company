use super::*;
use std::process::Command;

fn decisions(w: &Workspace) -> Value {
    w.show()["decisions"].clone()
}

#[test]
fn the_server_derives_and_guards_install_rule_changes() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let view = w.show();
    let task_thread = view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|thread| thread["id"] == task)
        .unwrap();
    assert_eq!(task_thread["target"], json!({"kind":"task","id":task}));
    let heads = w.install_repository();
    let mut ask = question(&w, &task, "commander");
    ask["options"] = json!([format!("Install {}", heads[0]), "Hold"]);
    w.apply("checked-no-change", "worker-a", ask.clone());
    let shown = w.show();
    let first = shown["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|question| question["id"] == "checked-no-change")
        .unwrap();
    assert!(first.get("rule_changes").is_none());

    ask["rule_changes"] =
        json!("| 규칙 | 경우 | 전 | 후 |\n|---|---|---|---|\n| fabricated | case | old | new |");
    ask["basis"] = thread(&w, &task)["basis"].clone();
    let refused = w
        .command("fabricated-install", "worker-a", ask)
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&refused.stderr);
    let output = String::from_utf8_lossy(&refused.stdout);
    assert!(
        !refused.status.success(),
        "stderr: {error}\nstdout: {output}"
    );
    assert!(error.contains("do not match the offered commit"), "{error}");
}

#[test]
fn a_changed_rule_file_cannot_skip_server_preparation() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let heads = w.install_repository();
    let repo = w.directory.path().join("install-repository");
    let file = repo.join("crates/ac-cli/src/journal/spec/Workspace/Unprepared.lean");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "-- an uncompiled changed rule fixture\n").unwrap();
    for args in [
        vec!["add", file.to_str().unwrap()],
        vec![
            "commit",
            "--quiet",
            "--allow-empty",
            "-m",
            "Change a rule file",
        ],
    ] {
        assert!(
            Command::new("git")
                .args(args)
                .current_dir(&repo)
                .status()
                .unwrap()
                .success()
        );
    }
    let head = String::from_utf8(
        Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(&repo)
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    assert_ne!(head.trim(), heads[0]);

    let mut ask = question(&w, &task, "commander");
    ask["options"] = json!([format!("Install {}", head.trim()), "Hold"]);
    let refused = w.command("unprepared", "worker-a", ask).output().unwrap();
    let error = String::from_utf8_lossy(&refused.stderr);
    assert!(!refused.status.success(), "{error}");
    assert!(
        error.contains("have not been prepared by the server"),
        "{error}"
    );
}

fn show_as_mending(w: &Workspace, actor: &str, thread: &str) -> Value {
    let view = super::super::success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "show"])
            .arg(&w.endpoint)
            .arg(w.credential(actor))
            .output()
            .unwrap(),
    );
    view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == thread)
        .unwrap()["status"]
        .clone()
}

#[test]
fn grounds_render_safe_and_mend_holds_the_question_until_a_redo() {
    let w = Workspace::new();
    let main = start(&w);
    let mut ask = question(&w, &main, "commander");
    ask["grounds"] = json!(
        "**Tailnet** move.\n\n| col | row |\n|---|---|\n| a | b |\n\n<script>alert(1)</script>\n\n[x](javascript:alert(1))"
    );
    ask["images"] = json!([]);
    ask["rule_changes"] = json!(
        "| 규칙 | 경우 | 전 | 후 |\n|---|---|---|---|\n| 평가자 자리 | 현재 메인 | 평가 불가 | 평가 가능 |"
    );
    let posted = w.apply("grounded", "worker-a", ask)["result"].clone();
    let shown = w.show();
    let viewed = shown["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == "grounded")
        .unwrap();
    assert_eq!(
        viewed["grounds"],
        json!(
            "**Tailnet** move.\n\n| col | row |\n|---|---|\n| a | b |\n\n<script>alert(1)</script>\n\n[x](javascript:alert(1))"
        )
    );
    let html = viewed["grounds_html"].as_str().unwrap();
    assert!(
        html.contains("<strong>Tailnet</strong>"),
        "grounds keep formatting: {html}"
    );
    assert!(html.contains("<table"), "grounds keep tables: {html}");
    assert!(
        viewed["rule_changes_html"]
            .as_str()
            .unwrap()
            .contains("<table")
    );
    assert!(!html.contains("<script"), "grounds drop scripts: {html}");
    assert!(
        !html.contains("javascript:"),
        "grounds drop javascript hrefs: {html}"
    );

    let mut bad = question(&w, &main, "commander");
    bad["images"] = json!(["no-such-image"]);
    w.reject("bad-grounds", "worker-a", bad);
    assert_eq!(
        w.show()["comments"].as_array().unwrap().len(),
        2,
        "refused grounds left no comment"
    );

    w.apply("mend", "commander", json!({"operation":"request_mend","thread":main,"question":"grounded","reason":"Wording is unclear."}));
    let mending = w.show()["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == "grounded")
        .unwrap()
        .clone();
    assert_eq!(mending["state"], json!("mending"));
    assert_eq!(
        decisions(&w),
        json!([{"question":"grounded","thread":main,"goal":null,"repository":null}]),
        "a mending question stays on the level-0 list with a redoing badge"
    );
    w.reject("answer-after-mend", "commander", json!({"operation":"answer","thread":main,"question":"grounded","basis":posted["response_basis"],"body":"Installation"}));

    let mut redo = question(&w, &main, "commander");
    redo["supersedes"] = json!("grounded");
    let redone = w.apply("redo", "worker-a", redo)["result"].clone();
    let past = w.show()["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == "grounded")
        .unwrap()
        .clone();
    assert_eq!(past["state"], json!("superseded"));
    w.apply("answer-redo", "commander", json!({"operation":"answer","thread":main,"question":"redo","basis":redone["response_basis"],"body":"Installation"}));

    let other = w.apply("other-discuss", "commander", json!({"operation":"discuss","target":{"kind":"main"},"body":"Another matter","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    let wrong = w.command("mend-wrong-thread", "commander", json!({"operation":"request_mend","thread":other,"question":"redo","reason":"Wrong thread."})).output().unwrap();
    assert!(
        !wrong.status.success(),
        "mend names one question in its own thread"
    );
}

#[test]
fn asking_again_after_stale_supersedes_the_old_question() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let ask = |args: &[&str]| -> std::process::Output {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "ask", &task])
            .args(args)
            .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
            .env("AC_SESSION_CREDENTIAL", w.credential("worker-a"))
            .env_remove("AC_REPLY_KEY")
            .output()
            .unwrap()
    };
    assert!(
        ask(&[
            "Which direction?",
            "--option",
            "Installation",
            "--option",
            "Whole first use"
        ])
        .status
        .success()
    );
    let q_old = w.show()["questions"][0]["id"].as_str().unwrap().to_owned();
    w.apply(
        "revise-changed",
        "commander",
        json!({"operation":"revise","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"],"title":"Repair the observed journey","requirements":"Changed criteria after the question.","consumer":"worker-b","reason":"The requirements changed."}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "stale");
    assert!(w.show()["decisions"].as_array().unwrap().is_empty());
    let out = ask(&[
        "Which direction?",
        "--option",
        "Installation",
        "--option",
        "Whole first use",
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let shown = w.show();
    let loser = shown["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == q_old)
        .unwrap();
    assert_eq!(loser["state"], "superseded");
    let winner = shown["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] != q_old)
        .unwrap();
    assert_eq!(winner["state"], "yours");
    w.apply(
        "answered",
        "commander",
        json!({"operation":"answer","thread":task,"question":winner["id"].as_str().unwrap(),"basis":winner["response_basis"].clone(),"body":"Installation"}),
    );
    let final_shown = w.show();
    assert!(final_shown["decisions"].as_array().unwrap().is_empty());
    assert_eq!(thread(&w, &task)["status"]["needs_me"], false);
    assert_eq!(thread(&w, &task)["status"]["also_needs_me"], false);
}

#[test]
fn mending_a_stale_question_still_shows_stale() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    w.apply("asked", "worker-a", question(&w, &task, "commander"));
    w.apply("mend", "commander", json!({ "operation": "request_mend", "thread": task, "question": "asked", "reason": "Wording is unclear." }));
    w.apply(
        "revise-changed",
        "commander",
        json!({ "operation": "revise", "task": task, "expected": thread(&w, &task)["basis"]["task"]["expected"], "title": "Repair the observed journey", "requirements": "Changed criteria after the mend.", "consumer": "worker-b", "reason": "The requirements changed." }),
    );
    assert_eq!(w.show()["questions"][0]["state"], "mending");
    // The stale signal belongs to main, who re-asks; the commander sees the
    // redoing card on level 0, not a stale todo beside it.
    let main_stale = show_as_mending(&w, "worker-a", &task);
    assert_eq!(main_stale["state"], "question_stale");
    assert_eq!(main_stale["needs_me"], true);
    assert_ne!(thread(&w, &task)["status"]["state"], "question_stale");
    assert_eq!(thread(&w, &task)["status"]["needs_me"], false);
    assert_eq!(
        decisions(&w)
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["question"].as_str().unwrap())
            .collect::<Vec<_>>(),
        vec!["asked"]
    );
}

#[test]
fn question_body_stays_verbatim_with_angle_brackets() {
    let w = Workspace::new();
    let main = start(&w);
    let mut ask = question(&w, &main, "commander");
    ask["body"] = json!("Use Vec<T> or Option<T> here?");
    w.apply("verbatim", "worker-a", ask);
    let shown = w.show();
    let viewed = shown["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == "verbatim")
        .unwrap();
    assert_eq!(viewed["body"], json!("Use Vec<T> or Option<T> here?"));
    let html = viewed["body_html"].as_str().unwrap();
    assert!(
        html.contains("&lt;T&gt;") && html.contains("&lt;T&gt;"),
        "verbatim angle brackets survive: {html}"
    );
    assert!(
        !html.contains("<T>"),
        "raw tag never reaches the page: {html}"
    );
}

#[test]
fn same_text_with_new_grounds_posts_a_new_decision() {
    let w = Workspace::new();
    let main = start(&w);
    let mut first = question(&w, &main, "commander");
    first["grounds"] = json!("First evidence.");
    w.apply("first-grounds", "worker-a", first);
    assert_eq!(w.show()["questions"].as_array().unwrap().len(), 1);
    let mut second = question(&w, &main, "commander");
    second["grounds"] = json!("Second evidence.");
    w.apply("second-grounds", "worker-a", second);
    let shown = w.show();
    let questions = shown["questions"].as_array().unwrap();
    assert_eq!(
        questions.len(),
        2,
        "new grounds must not be dropped: {shown}"
    );
    let grounds: Vec<_> = questions
        .iter()
        .map(|q| q["grounds"].as_str().unwrap().to_owned())
        .collect();
    assert!(grounds.contains(&"Second evidence.".to_owned()));
}

#[test]
fn evidence_page_stays_verbatim_new_evidence_posts_new_decision_and_oversize_is_refused() {
    let w = Workspace::new();
    let main = start(&w);
    let page = "<!doctype html><html><body><canvas id=\"c\"></canvas><script>window.__p=1</script></body></html>";
    let mut first = question(&w, &main, "commander");
    first["evidence_html"] = json!(page);
    w.apply("evidence-first", "worker-a", first);
    assert_eq!(w.show()["questions"].as_array().unwrap().len(), 1);
    let mut second = question(&w, &main, "commander");
    second["evidence_html"] = json!("<!doctype html><html><body><p>second</p></body></html>");
    w.apply("evidence-second", "worker-a", second);
    let shown = w.show();
    let questions = shown["questions"].as_array().unwrap();
    assert_eq!(
        questions.len(),
        2,
        "new evidence must not be dropped: {shown}"
    );
    // The state carries only the flag: accumulated evidence must not ride
    // along in every read.
    assert!(
        questions
            .iter()
            .all(|q| q["evidence_present"] == json!(true) && q.get("evidence_html").is_none()),
        "state carries flag only: {shown}"
    );
    let mut big = question(&w, &main, "commander");
    big["evidence_html"] = json!(vec!["x"; 262145].into_iter().collect::<String>());
    w.reject("evidence-big", "worker-a", big);
    assert_eq!(
        w.show()["questions"].as_array().unwrap().len(),
        2,
        "oversize evidence left no question"
    );
}

#[test]
fn grounds_angle_brackets_stay_literal() {
    let w = Workspace::new();
    let main = start(&w);
    let mut ask = question(&w, &main, "commander");
    ask["grounds"] = json!("Use Vec<T> or Option<T> here?");
    w.apply("grounds-verbatim", "worker-a", ask);
    let shown = w.show();
    let viewed = shown["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == "grounds-verbatim")
        .unwrap();
    assert_eq!(viewed["grounds"], json!("Use Vec<T> or Option<T> here?"));
    let html = viewed["grounds_html"].as_str().unwrap();
    assert!(
        html.contains("&lt;T&gt;"),
        "angle brackets stay literal: {html}"
    );
    assert!(
        !html.contains("<T>"),
        "raw tag never reaches the page: {html}"
    );
}

#[test]
fn grounds_code_keeps_original_brackets_while_prose_stays_literal() {
    let w = Workspace::new();
    let main = start(&w);
    let mut ask = question(&w, &main, "commander");
    ask["grounds"] = json!(
        "Use Vec<T> in prose.\n\nUse `Vec<T>` inline.\n\n```rust\nlet v: Vec<T> = vec![];\n```"
    );
    w.apply("grounds-code", "worker-a", ask);
    let shown = w.show();
    let viewed = shown["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == "grounds-code")
        .unwrap();
    let html = viewed["grounds_html"].as_str().unwrap();
    // Both display Vec<T> as text; neither shows entity spellings.
    // A pre-escaped code span would double-escape to &amp;lt;.
    assert!(
        !html.contains("&amp;lt;"),
        "code must not show entity spellings: {html}"
    );
    assert!(
        html.contains("<code>Vec&lt;T&gt;</code>"),
        "inline code keeps original brackets: {html}"
    );
    assert!(
        html.contains("Vec&lt;T&gt; in prose"),
        "ground prose Vec<T> renders as text: {html}"
    );
}
