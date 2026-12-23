use super::*;
#[path = "mcp_http.rs"]
mod http;
use std::{
    io::Write,
    process::{Command, Stdio},
};

pub(super) fn run(w: &Workspace, thread: &str, actor: &str, calls: &[Value]) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "mcp", &w.endpoint])
        .arg(w.credential(actor))
        .arg(thread)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for request in [
        json!({"jsonrpc":"2.0","method":"initialize","id":"start","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"fixture","version":"1"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":0,"method":"tools/list"}),
    ] {
        writeln!(input, "{request}").unwrap();
    }
    for (i, call) in calls.iter().enumerate() {
        let request = json!({"jsonrpc":"2.0","id":i+1,"method":"tools/call","params":call});
        writeln!(input, "{request}").unwrap();
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let responses: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(responses.len(), calls.len() + 2);
    assert_eq!(responses[0]["result"]["protocolVersion"], "2025-11-25");
    assert!(
        responses[1]["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["name"] == "decisions")
    );
    responses
        .into_iter()
        .skip(2)
        .enumerate()
        .map(|(i, r)| {
            assert_eq!(r["id"], i + 1);
            r["result"].clone()
        })
        .collect()
}

pub(super) fn data(result: &Value) -> Value {
    assert_eq!(result["isError"], false, "{result}");
    serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap()
}

#[test]
fn session_tools_preserve_provenance_retry_keys_and_the_deciding_actor() {
    let w = Workspace::new();
    let main = start(&w);
    w.apply("other","commander",json!({"operation":"discuss","target":{"kind":"main"},"body":"Separate conversation","session":null}));
    let q = w.apply("choice", "worker-a", question(&w, &main, "commander"))["result"].clone();
    let relay = json!({"name":"record_statement","arguments":{"conversation":"provider/example","event":"u3","revision":"1","text":"  Maybe?\n  "}});
    let mut changed = relay.clone();
    changed["arguments"]["text"] = json!("Approved");
    let mut correction = changed.clone();
    correction["arguments"]["revision"] = json!("2");
    let proposal = json!({"name":"propose_goal","arguments":{"key":"goal","title":"First use","intent":"Try only the first step"}});
    let decisions = json!({"name":"decisions"});
    let out = run(
        &w,
        &main,
        "worker-b",
        &[
            json!({"name":"status"}),
            relay.clone(),
            changed,
            correction,
            proposal.clone(),
            json!({"name":"suggest_answer","arguments":{"key":"draft","question":"choice","text":"Installation"}}),
            decisions.clone(),
            json!({"name":"evidence"}),
            json!({"name":"evidence","arguments":{"thread":"ws-other-thread"}}),
            json!({"name":"answer","arguments":{"actor":"commander"}}),
        ],
    );
    assert_eq!(data(&out[0])["thread"]["id"], main);
    let officer = &data(&out[0])["officer"];
    assert_eq!(officer["latest"]["thread"], "ws-other-thread");
    assert!(officer["latest"].get("body").is_none());
    assert!(!officer.to_string().contains("Separate conversation"));
    assert!(
        officer["left"]
            .as_array()
            .unwrap()
            .iter()
            .all(|l| l["origin"] != "unverified_quote")
    );
    assert_eq!(data(&out[1])["actor"], "worker-b");
    assert_eq!(out[2]["isError"], true);
    for result in &out[3..6] {
        data(result);
    }
    assert!(data(&out[6])[0]["answer"].is_null());
    let evidence = data(&out[7]);
    assert_eq!(evidence.as_array().unwrap().len(), 6);
    assert!(!evidence.to_string().contains("Separate conversation"));
    assert_eq!(evidence[2]["actor"], "worker-b");
    let body = evidence[2]["body"].as_str().unwrap();
    assert!(body.starts_with("Unverified"));
    assert_eq!(
        serde_json::from_str::<Value>(body.lines().nth(1).unwrap()).unwrap(),
        relay["arguments"]
    );
    assert!(out[8..].iter().all(|r| r["isError"] == true));

    let retry = run(&w, &main, "worker-b", &[relay, proposal.clone()]);
    assert_eq!(retry, [out[1].clone(), out[4].clone()]);
    let mut fresh = proposal;
    fresh["arguments"]["key"] = json!("fresh");
    let rejected = run(&w, &main, "commander", &[fresh]);
    assert_eq!(rejected[0]["isError"], true);
    assert_eq!(
        rejected[0]["content"][0]["text"],
        "MCP requires a session credential"
    );
    let own = json!({"name":"propose_goal","arguments":{"key":"own","title":"Own","intent":"Own"}});
    let state = w.show();
    assert_eq!(state["comments"].as_array().unwrap().len(), 7);
    data(&run(&w, &main, "worker-a", &[own])[0]);
    let owed: Vec<_> = w.show()["owed_replies"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["actor"] != "commander")
        .map(|row| {
            row["body"]
                .as_str()
                .unwrap()
                .lines()
                .next()
                .unwrap()
                .to_owned()
        })
        .collect();
    let quote = "Unverified user quote relayed by a session";
    assert_eq!(owed, [quote, quote, "Session goal proposal"]);
    let debts = http::relay::peer_debts(&w);
    assert_eq!(debts.len(), 3, "{debts:?}");
    for (key, d) in ["done", "fixed"].into_iter().zip(&debts) {
        w.apply(key,"worker-a",json!({"operation":"comment","thread":main,"body":"Done","in_reply_to":d["comment"],"reply_digest":d["digest"]}));
    }
    let left = http::relay::peer_debts(&w);
    assert!(matches!(&left[..], [d] if d["body"].as_str().unwrap().starts_with("Session goal")));
    assert_eq!(state["journal"]["missions"], json!([]));
    assert_eq!(state["questions"][0]["current"], true);
    w.apply("confirmed","commander",json!({"operation":"answer","thread":main,"question":"choice","basis":q["response_basis"],"body":"Whole first use"}));
    let answer = data(&run(&w, &main, "worker-b", &[decisions])[0])[0]["answer"].clone();
    assert_eq!(answer["actor"], "commander");
    assert_eq!(answer["body"], "Whole first use");
}

#[test]
fn a_task_thread_is_read_narrowed_to_the_task_and_not_through_the_whole_snapshot() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let note = json!({"operation":"comment","thread":task,"body":"A note on the task"});
    w.apply("note", "commander", note);
    let other = w.apply("other", "commander", json!({"operation":"discuss","target":{"kind":"main"},"body":"A separate matter","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let poison = "UPDATE workspace_comments SET source='{}' WHERE thread=?1";
    db.execute(poison, [&other]).unwrap();
    let whole = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "show", &w.endpoint])
        .arg(w.credential("commander"))
        .output()
        .unwrap();
    assert!(!whole.status.success());
    let out = run(
        &w,
        &task,
        "worker-a",
        &[json!({"name":"status"}), json!({"name":"evidence"})],
    );
    assert_eq!(data(&out[0])["thread"]["id"], task);
    let evidence = data(&out[1]);
    let mut notes = evidence.as_array().into_iter().flatten();
    let noted = notes.any(|c| c["body"] == "A note on the task");
    assert!(noted, "{evidence}");
}
