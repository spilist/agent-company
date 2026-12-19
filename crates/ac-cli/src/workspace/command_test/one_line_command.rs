use super::*;
use std::process::Command;

#[test]
fn one_line_promise_reads_the_latest_commander_source_and_replays() {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    let send = || {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args([
                "workspace",
                "promise",
                &thread,
                "I will finish the recorded change.",
                "2099-12-20T00:00:00Z",
            ])
            .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
            .env("AC_SESSION_CREDENTIAL", w.credential("worker-a"))
            .env("AC_REPLY_KEY", "one-line-promise")
            .output()
            .unwrap()
    };
    let first = success(send());
    assert_eq!(first, success(send()));
    let view = w.show();
    let promise = view["promises"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["body"] == "I will finish the recorded change.")
        .unwrap();
    assert_eq!(promise["source"], view["comments"][0]["id"]);
    assert_eq!(
        view["promises"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row["id"] == "one-line-promise")
            .count(),
        1
    );
}

#[test]
fn one_line_promise_refuses_both_source_forms() {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args([
            "workspace",
            "promise",
            &thread,
            "I will not silently drop a source.",
            "2099-12-20T00:00:00Z",
            "--source",
            "request",
            "--observation",
            &format!("ac.workspace:request:{}", "0".repeat(64)),
        ])
        .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
        .env("AC_SESSION_CREDENTIAL", w.credential("worker-a"))
        .env("AC_REPLY_KEY", "one-line-both-sources")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("either --source or --observation"));
}

fn commanded(w: &Workspace) {
    w.open();
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("commission", "commander", json!({"operation":"commission","role":"main","sessions":["worker-a","worker-b"],"scope":{"kind":"company"},"capabilities":["create","work","manage","assess","publish"],"source":source,"reason":"Bounded fixture standing responsibility"}));
    w.apply("bind-a", "worker-a", json!({"operation":"bind","commission":"commission","generation":0,"session":"worker-a","reason":"Reconstruct outstanding responsibilities","evidence":[{"reference":"fixture provider enrollment","observation":"The named session is registered."}]}));
}

#[test]
fn one_line_interpret_and_work_read_the_current_basis_without_json() {
    let w = Workspace::new();
    commanded(&w);
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    let run = |args: Vec<&str>, key: &str| {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(args)
            .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
            .env("AC_SESSION_CREDENTIAL", w.credential("worker-a"))
            .env("AC_REPLY_KEY", key)
            .output()
            .unwrap()
    };
    let interpreted = success(run(
        vec![
            "workspace",
            "interpret",
            &thread,
            "Keep commitments",
            "Record the commander's future commitments.",
        ],
        "one-line-interpret",
    ));
    let mission = interpreted["result"]["object"].as_str().unwrap().to_owned();
    success(run(
        vec![
            "workspace",
            "work",
            &thread,
            "Record promises",
            "A visible commitment has a durable record.",
            "worker-b",
            "--mission",
            &mission,
        ],
        "one-line-work",
    ));
    let view = w.show();
    assert!(
        view["journal"]["missions"]
            .as_array()
            .unwrap()
            .iter()
            .any(
                |row| row["revisions"].as_array().unwrap().last().unwrap()["title"]
                    == "Keep commitments"
            )
    );
    assert!(
        view["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .any(
                |row| row["revisions"].as_array().unwrap().last().unwrap()["title"]
                    == "Record promises"
            )
    );
}
