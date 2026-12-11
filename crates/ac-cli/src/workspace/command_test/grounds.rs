use super::*;
use std::process::Command;

fn decisions(w: &Workspace) -> Value {
    w.show()["decisions"].clone()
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
        json!([]),
        "a mending question leaves the decisions list"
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
    assert_eq!(thread(&w, &task)["status"]["state"], "question_stale");
    assert_eq!(thread(&w, &task)["status"]["needs_me"], true);
    assert_eq!(thread(&w, &task)["status"]["also_needs_me"], true);
    assert_eq!(decisions(&w), json!([]));
}
