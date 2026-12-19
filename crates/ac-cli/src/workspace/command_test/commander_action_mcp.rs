use super::*;
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn question_by_id<'a>(view: &'a Value, id: &str) -> &'a Value {
    view["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == id)
        .unwrap()
}

#[test]
fn mcp_ask_supersedes_targets_one_open_question_and_preserves_the_other() {
    let (w, thread, _mock) = setup("claude");
    for (key, body) in [
        ("mcp-q1", "장치 A에 로그인해 주세요."),
        ("mcp-q2", "장치 B에 로그인해 주세요."),
    ] {
        w.apply(
            key,
            "worker-a",
            json!({
                "operation":"question","thread":thread,"basis":basis(&w,&thread),
                "body":body,"options":["했다","나중에"],"steps":[format!("{body} 단계")],
                "respondent":"commander","affects":[],"alongside":true
            }),
        );
    }
    let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "mcp", &w.endpoint])
        .arg(w.credential("worker-a"))
        .arg(&thread)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for request in [
        json!({"jsonrpc":"2.0","method":"initialize","id":"start","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"fixture","version":"1"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"ask","arguments":{
            "key":"mcp-q1-fixed","body":"장치 A에 다시 로그인해 주세요.","options":"했다
        나중에","steps":"장치 A에서 다시 로그인","supersedes":"mcp-q1"
        }}}),
    ] {
        writeln!(input, "{request}").unwrap();
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let view = w.show();
    assert_eq!(question_by_id(&view, "mcp-q1")["state"], "superseded");
    assert_eq!(question_by_id(&view, "mcp-q2")["state"], "yours");
    assert_eq!(question_by_id(&view, "mcp-q2")["current"], true);
    assert_eq!(
        question_by_id(&view, "mcp-q1-fixed")["supersedes"],
        "mcp-q1"
    );
    assert_eq!(question_by_id(&view, "mcp-q1-fixed")["state"], "yours");
}

#[test]
fn mcp_ask_alongside_keeps_a_stale_question_open() {
    let (w, thread, _mock) = setup("claude");
    w.apply(
        "mcp-stale",
        "worker-a",
        json!({
            "operation":"question","thread":thread,"basis":basis(&w,&thread),
            "body":"장치 A에 로그인해 주세요.","options":["했다","나중에"],
            "steps":["장치 A에서 ac 로그인"],"respondent":"commander","affects":[]
        }),
    );
    w.apply(
        "revise-stale",
        "commander",
        json!({
            "operation":"revise","task":thread,
            "expected":basis(&w,&thread)["task"]["expected"],
            "title":"Changed task","requirements":"Changed criteria after the question.",
            "consumer":"worker-a","reason":"The requirements changed."
        }),
    );
    assert_eq!(question_by_id(&w.show(), "mcp-stale")["state"], "stale");
    let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "mcp", &w.endpoint])
        .arg(w.credential("worker-a"))
        .arg(&thread)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for request in [
        json!({"jsonrpc":"2.0","method":"initialize","id":"start","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"fixture","version":"1"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"ask","arguments":{
            "key":"mcp-stale-new","body":"장치 B에 로그인해 주세요.","options":"했다\n나중에","steps":"장치 B에서 로그인","alongside":"keep"
        }}}),
    ] {
        writeln!(input, "{request}").unwrap();
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let view = w.show();
    assert_eq!(question_by_id(&view, "mcp-stale")["state"], "stale");
    let new = question_by_id(&view, "mcp-stale-new");
    assert_eq!(new["state"], "yours");
    assert_eq!(new["current"], true);
    assert!(new["supersedes"].is_null());
}
