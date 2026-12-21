use super::switch_support::*;
use super::*;
use sha2::{Digest, Sha256};
use std::{
    fs,
    net::{TcpListener, TcpStream},
    process::Command,
    time::{Duration, Instant},
};

#[test]
fn fixed_address_switch_keeps_thread_results_and_retires_the_old_host() {
    let w = Workspace::new();
    let main = start(&w);
    let other = w.apply(
        "other",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Separate conversation","session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply(
        "main-frame",
        "worker-a",
        super::super::super::frame(&w, &main),
    );
    w.apply(
        "other-frame",
        "worker-a",
        super::super::super::frame(&w, &other),
    );
    super::super::super::create_work(&w, &main);
    let other_basis = super::super::super::thread(&w, &other)["basis"].clone();
    let other_q = w.apply(
        "other-question",
        "worker-a",
        json!({"operation":"question","thread":other,"basis":other_basis,"body":"Separate question?","options":["Separate option"],"respondent":"worker-b","affects":[],"supersedes":null}),
    )["result"]
        .clone();
    let other_qid = other_q["id"].as_str().unwrap().to_owned();
    w.apply(
        "other-answer",
        "worker-b",
        json!({"operation":"answer","thread":other,"question":other_qid,"basis":other_q["response_basis"],"body":"Separate answer"}),
    );
    let main_q = w.apply(
        "main-question",
        "worker-a",
        super::super::super::question(&w, &main, "worker-b"),
    )["result"]
        .clone();
    let main_qid = main_q["id"].as_str().unwrap().to_owned();
    w.apply(
        "main-answer",
        "worker-b",
        json!({"operation":"answer","thread":main,"question":main_qid,"basis":main_q["response_basis"],"body":"Whole first use"}),
    );
    let show = w.show();
    let answer_of = |id: &str| {
        show["questions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|q| q["id"] == id)
            .unwrap()["answer"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let main_answer_id = answer_of(&main_qid);
    let other_answer_id = answer_of(&other_qid);
    let token_a = w.directory.path().join("host-a.token");
    let mut a = launch(entry(
        &w,
        "127.0.0.1:0",
        &token_a,
        "worker-b",
        &main,
        "write",
    ));
    let token = fs::read_to_string(&token_a).unwrap();
    let token_b = w.directory.path().join("host-b.token");
    copy_token(&token_b, &token);
    let mut b = launch(entry(
        &w,
        "127.0.0.1:0",
        &token_b,
        "worker-b",
        &main,
        "write",
    ));
    let router = Router::start();
    router.set(Some(address_of(&a.url)));
    let fixed = router.url();
    let (ok, said) = check_session(&fixed, &token_a, &main, "write", "worker-b");
    assert!(
        ok && said.contains("confirmed on installed executable"),
        "{said}"
    );
    let local_a = address_of(&a.url).to_string();
    let (ok, said) = check_session(&local_a, &token_a, &main, "write", "worker-b");
    assert!(ok && said.contains("Local MCP initialize"), "{said}");
    let (failed, decisions_before) = call(&fixed, &token, "decisions", json!({}));
    assert!(!failed, "{decisions_before}");
    assert!(
        decisions_before.contains(&main_qid)
            && decisions_before.contains(&main_answer_id)
            && decisions_before.contains("Whole first use")
            && decisions_before.contains("worker-b")
            && !decisions_before.contains(&other_qid)
            && !decisions_before.contains(&other_answer_id)
            && !decisions_before.contains("Separate answer"),
        "{decisions_before}"
    );
    let (failed, status_before) = call(&fixed, &token, "status", json!({}));
    assert!(!failed, "{status_before}");
    let before: Value = serde_json::from_str(&status_before).unwrap();
    assert_eq!(before["thread"]["id"], main);
    assert_eq!(before["viewer"], "worker-b");
    assert!(
        !before["interpretations"].as_array().unwrap().is_empty(),
        "{before}"
    );

    let local_b = address_of(&b.url).to_string();
    let (ok, said) = check_session(&local_b, &token_a, &main, "write", "worker-b");
    assert!(ok, "{said}");

    let quote = json!({"conversation":"provider/example","event":"u1","revision":"1","text":"Before switch"});
    let (failed, first) = call(&fixed, &token, "record_statement", quote.clone());
    assert!(!failed, "{first}");
    let once = comment_count(&w);
    let quote_lost =
        json!({"conversation":"provider/example","event":"u2","revision":"1","text":"Lost reply"});
    let before_lost = comment_count(&w);
    raw_post(
        &fixed,
        &token,
        &tool("record_statement", quote_lost.clone()),
    );
    let waiting = Instant::now();
    while comment_count(&w) == before_lost {
        assert!(waiting.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(comment_count(&w), once + 1);
    let lost_identity = json!([
        quote_lost["conversation"],
        quote_lost["event"],
        quote_lost["revision"]
    ]);
    let lost_digest: String = Sha256::digest(
        serde_json::to_vec(&json!([main, "record_statement", lost_identity])).unwrap(),
    )
    .iter()
    .map(|byte| format!("{byte:02x}"))
    .collect();
    let lost_key = format!("mcp-{lost_digest}");
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let stored: String = db
        .query_row(
            "SELECT receipt FROM workspace_requests WHERE key=?1",
            [&lost_key],
            |row| row.get(0),
        )
        .unwrap();
    let stored: Value = serde_json::from_str(&stored).unwrap();
    let a_said = a.said();
    assert!(
        a_said.contains("mcp tools/call status") && a_said.contains("record_statement"),
        "{a_said}"
    );
    assert!(TcpStream::connect(address_of(&a.url)).is_err());
    router.set(Some(address_of(&b.url)));
    let (ok, said) = check_session(&fixed, &token_a, &main, "write", "worker-b");
    assert!(
        ok && said.contains("confirmed on installed executable"),
        "{said}"
    );
    let (failed, replayed) = call(&fixed, &token, "record_statement", quote.clone());
    assert!(!failed && replayed == first, "{replayed}");
    assert_eq!(comment_count(&w), once + 1);
    let (failed, lost_receipt) = call(&fixed, &token, "record_statement", quote_lost.clone());
    assert!(!failed, "{lost_receipt}");
    let receipt: Value = serde_json::from_str(&lost_receipt).unwrap();
    assert_eq!(receipt, stored);
    assert_eq!(receipt["key"], lost_key);
    assert_eq!(receipt["actor"], "worker-b");
    let lost_comment = receipt["result"]["comment"].as_str().unwrap();
    assert_eq!(
        w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|comment| comment["id"] == lost_comment)
            .count(),
        1
    );
    assert_eq!(comment_count(&w), once + 1);
    let (failed, lost_again) = call(&fixed, &token, "record_statement", quote_lost);
    assert!(!failed);
    assert_eq!(serde_json::from_str::<Value>(&lost_again).unwrap(), stored);
    assert_eq!(comment_count(&w), once + 1);
    let changed =
        json!({"conversation":"provider/example","event":"u2","revision":"1","text":"Different"});
    let (failed, refused) = call(&fixed, &token, "record_statement", changed);
    assert!(failed && refused.contains("different input"), "{refused}");
    assert_eq!(comment_count(&w), once + 1);

    let (failed, decisions_after) = call(&fixed, &token, "decisions", json!({}));
    assert!(!failed, "{decisions_after}");
    assert_eq!(decisions_after, decisions_before);
    let (failed, status_after) = call(&fixed, &token, "status", json!({}));
    assert!(!failed, "{status_after}");
    let after: Value = serde_json::from_str(&status_after).unwrap();
    assert_eq!(after["thread"]["id"], main);
    assert_eq!(after["viewer"], before["viewer"]);
    assert_eq!(after["interpretations"], before["interpretations"]);
    assert_eq!(after["frames"], before["frames"]);
    assert!(!after.to_string().contains("Separate conversation"));
    let (failed, evidence) = call(&fixed, &token, "evidence", json!({}));
    assert!(!failed, "{evidence}");
    assert!(
        evidence.contains("Before switch")
            && evidence.contains("Lost reply")
            && evidence.contains("worker-b")
            && !evidence.contains("Separate conversation"),
        "{evidence}"
    );
    let (ok, said) = check(&fixed, &token_a, &other, Some("write"));
    assert!(!ok && said.contains("expected thread and board"), "{said}");
    let (ok, said) = check(&fixed, &token_a, &main, Some("read"));
    assert!(!ok && said.contains("expected read mode"), "{said}");
    let (ok, said) = check(&fixed, &token_a, &main, None);
    assert!(ok, "{said}");
    let token_c = w.directory.path().join("host-c.token");
    let c = launch(entry(
        &w,
        "127.0.0.1:0",
        &token_c,
        "worker-b",
        &main,
        "write",
    ));
    let (ok, said) = check(
        &address_of(&c.url).to_string(),
        &token_c,
        &main,
        Some("write"),
    );
    assert!(ok, "{said}");
    let (ok, said) = check(
        &address_of(&c.url).to_string(),
        &token_a,
        &main,
        Some("write"),
    );
    assert!(!ok && said.contains("refused authorization"), "{said}");
    router.set(Some(address_of(&c.url)));
    let (ok, said) = check(&fixed, &token_a, &main, Some("write"));
    assert!(!ok && said.contains("refused authorization"), "{said}");
    drop(c);
    router.set(None);
    let (ok, said) = check(&fixed, &token_a, &main, Some("write"));
    assert!(
        !ok && said.contains("fixed address did not answer"),
        "{said}"
    );
    router.set(Some(address_of(&b.url)));
    let b_said = b.said();
    assert!(
        b_said.contains("mcp tools/call status")
            && b_said.contains("record_statement")
            && b_said.contains("evidence"),
        "{b_said}"
    );
}

#[test]
fn candidate_preflight_rejects_wrong_mode_thread_token_and_bad_targets() {
    let w = Workspace::new();
    let main = start(&w);
    super::super::super::create_work(&w, &main);
    let other = w.apply(
        "other",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Separate conversation","session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    let token_a = w.directory.path().join("a.token");
    let mut a = launch(entry(
        &w,
        "127.0.0.1:0",
        &token_a,
        "worker-b",
        &main,
        "write",
    ));
    let token = fs::read_to_string(&token_a).unwrap();
    let token_b = w.directory.path().join("b.token");
    copy_token(&token_b, &token);
    let mut b = launch(entry(
        &w,
        "127.0.0.1:0",
        &token_b,
        "worker-b",
        &main,
        "read",
    ));
    let token_c = w.directory.path().join("c.token");
    let mut c = launch(entry(
        &w,
        "127.0.0.1:0",
        &token_c,
        "worker-b",
        &main,
        "write",
    ));
    let (a_addr, b_addr, c_addr) = (
        address_of(&a.url).to_string(),
        address_of(&b.url).to_string(),
        address_of(&c.url).to_string(),
    );
    let (ok, said) = check(&a_addr, &token_a, &main, Some("write"));
    assert!(ok, "{said}");
    let (ok, said) = check(&a_addr, &token_a, &main, Some("read"));
    assert!(!ok && said.contains("expected read mode"), "{said}");
    let (ok, said) = check(&b_addr, &token_b, &main, Some("write"));
    assert!(!ok && said.contains("expected write mode"), "{said}");
    let (ok, said) = check(&b_addr, &token_b, &main, Some("read"));
    assert!(ok, "{said}");
    let (ok, said) = check(&b_addr, &token_b, &other, Some("read"));
    assert!(!ok && said.contains("expected thread and board"), "{said}");
    let (ok, said) = check(&c_addr, &token_c, &main, Some("write"));
    assert!(ok, "{said}");
    let (ok, said) = check(&c_addr, &token_a, &main, Some("write"));
    assert!(!ok && said.contains("refused authorization"), "{said}");
    let missing = w.directory.path().join("missing.token");
    let userinfo = format!("https://user{}localhost/mcp", char::from(b'@'));
    for target in [
        "http://example.com/mcp".to_owned(),
        "https://ac.example.com/other".to_owned(),
        userinfo,
        "https://ac.example.com/mcp?x=1".to_owned(),
        "https://ac.example.com/mcp#f".to_owned(),
        "ftp://127.0.0.1/mcp".to_owned(),
    ] {
        let (ok, said) = check(&target, &missing, &main, Some("write"));
        assert!(
            !ok && said.contains("Use a loopback MCP listening address or an HTTPS URL")
                && !said.contains("owner-only MCP token file"),
            "{target}: {said}"
        );
    }
    let (ok, said) = check(
        "https://ac.example.com:10000/mcp",
        &missing,
        &main,
        Some("write"),
    );
    assert!(!ok && said.contains("owner-only MCP token file"), "{said}");
    let token_d = w.directory.path().join("d.token");
    copy_token(&token_d, &token);
    let mut d = launch(entry(
        &w,
        "127.0.0.1:0",
        &token_d,
        "worker-a",
        &main,
        "write",
    ));
    let d_addr = address_of(&d.url).to_string();
    let (ok, said) = check_session(&d_addr, &token_d, &main, "write", "worker-a");
    assert!(ok, "{said}");
    let (ok, said) = check_session(&d_addr, &token_d, &main, "write", "worker-b");
    assert!(
        !ok && said.contains("viewer differs from the expected session"),
        "{said}"
    );
    let (ok, said) = check(&d_addr, &token_d, &main, Some("write"));
    assert!(ok, "{said}");
    let (ok, said) = check_session(&a_addr, &token_a, &main, "write", "worker-a");
    assert!(
        !ok && said.contains("viewer differs from the expected session"),
        "{said}"
    );
    let (ok, said) = check(&a_addr, &token_a, &main, Some("all"));
    assert!(!ok && said.contains("read or write"), "{said}");
    let _ = (a.said(), b.said(), c.said(), d.said());
}

#[test]
fn unreachable_controller_leaves_no_entry_or_token() {
    let w = Workspace::new();
    let main = start(&w);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let dead = listener.local_addr().unwrap();
    drop(listener);
    let token = w.directory.path().join("entry.token");
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "mcp-http", "127.0.0.1:0"])
        .arg(&token)
        .arg(format!("http://{dead}/agent-company"))
        .arg(w.credential("worker-b"))
        .args([main.as_str(), "write"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(!token.exists());
    assert!(
        !String::from_utf8_lossy(&output.stderr).trim().is_empty()
            || !String::from_utf8_lossy(&output.stdout).trim().is_empty()
    );
}
