use super::{question_premise::*, *};
use std::process::Command;

#[test]
fn question_text_and_grounds_render_safely_and_keep_what_was_written() {
    let w = Workspace::new();
    let main = start(&w);
    let body = "Use Vec<T> or Option<T> here?";
    let grounds = "**Tailnet** Vec<T> in prose.\n\n| col | row |\n|---|---|\n| a | b |\n\n`Vec<T>` inline.\n\n```rust\nlet v: Vec<T> = vec![];\n```\n\n<script>alert(1)</script>\n\n[x](javascript:alert(1))";
    let mut ask = question(&w, &main, "commander");
    ask["body"] = json!(body);
    ask["grounds"] = json!(grounds);
    ask["images"] = json!([]);
    w.apply("grounded", "worker-a", ask);
    let q = w.show()["questions"][0].clone();
    assert_eq!((&q["body"], &q["grounds"]), (&json!(body), &json!(grounds)));
    assert_eq!(
        q["body_html"],
        "<p>Use Vec&lt;T&gt; or Option&lt;T&gt; here?</p>"
    );
    let html = q["grounds_html"].as_str().unwrap();
    for kept in [
        "<strong>Tailnet</strong> Vec&lt;T&gt; in prose",
        "<table",
        "<code>Vec&lt;T&gt;</code>",
        "let v: Vec&lt;T&gt; = vec![];",
    ] {
        assert!(html.contains(kept), "{kept}: {html}");
    }
    for refused in ["<script", "<T>", "javascript:"] {
        assert!(!html.contains(refused), "{refused}: {html}");
    }
}

#[test]
fn new_grounds_or_evidence_ask_anew_and_unusable_ones_are_refused() {
    let w = Workspace::new();
    let main = start(&w);
    let with = |field: &str, value: Value| {
        let mut ask = question(&w, &main, "commander");
        ask[field] = value;
        ask
    };
    for (key, field, text) in [
        ("grounds-1", "grounds", "First evidence."),
        ("grounds-2", "grounds", "Second evidence."),
        ("page-1", "evidence_html", "<script>window.__p=1</script>"),
        ("page-2", "evidence_html", "<p>second</p>"),
    ] {
        w.apply(key, "worker-a", with(field, json!(text)));
        let view = w.show();
        let questions = view["questions"].as_array().unwrap();
        let last = questions.last().unwrap();
        assert_eq!(last["id"], key);
        // The state carries only the flag: accumulated evidence must not ride along in every read.
        assert!(questions.iter().all(|q| q.get("evidence_html").is_none()));
        match field {
            "grounds" => assert_eq!(last["grounds"], text),
            _ => assert!(questions[2..].iter().all(|q| q["evidence_present"] == true)),
        }
    }
    let oversize = with("evidence_html", json!("x".repeat(262_145)));
    w.reject("evidence-big", "worker-a", oversize);
    let missing = with("images", json!(["no-such-image"]));
    w.reject("no-image", "worker-a", missing);
    let removed = json!({"operation":"request_mend","thread":main,"question":"page-2","reason":"Wording is unclear."});
    w.reject("removed-mend", "commander", removed);
}

#[test]
fn asking_again_after_stale_supersedes_the_old_question() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let ask = || {
        super::super::success(
            Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["workspace", "ask", &task, "Which direction?"])
                .args(["--option", "Installation", "--option", "Whole first use"])
                .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
                .env("AC_SESSION_CREDENTIAL", w.credential("worker-a"))
                .env_remove("AC_REPLY_KEY")
                .output()
                .unwrap(),
        )
    };
    ask();
    change_requirements(&w, "changed", &task);
    assert_eq!(w.show()["questions"][0]["state"], "stale");
    assert_eq!(w.show()["decisions"], json!([]));
    ask();
    let shown = w.show();
    assert_eq!(shown["questions"][0]["state"], "superseded");
    let winner = &shown["questions"][1];
    assert_eq!(winner["state"], "yours");
    let id = winner["id"].as_str().unwrap();
    w.apply(
        "answered",
        "commander",
        answer(&task, id, &winner["response_basis"]),
    );
    assert_eq!(w.show()["decisions"], json!([]));
    assert_eq!(thread(&w, &task)["status"]["needs_me"], false);
    assert_eq!(thread(&w, &task)["status"]["also_needs_me"], false);
}
