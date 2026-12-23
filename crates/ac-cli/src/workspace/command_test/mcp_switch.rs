use super::*;
use sha2::{Digest, Sha256};

fn local(url: &str) -> &str {
    url.trim_start_matches("http://").trim_end_matches("/mcp")
}

#[test]
fn a_second_host_replays_a_lost_reply_and_each_wrong_connection_is_named() {
    let w = Workspace::new();
    let main = start(&w);
    let other = w.apply("other","commander",json!({"operation":"discuss","target":{"kind":"main"},"body":"Separate conversation","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    for (thread, key, words) in [
        (&main, "ours", "Whole first use"),
        (&other, "theirs", "Separate answer"),
    ] {
        let ask = crate::conversation::question(&w, thread, "worker-b");
        let asked = w.apply(key, "worker-a", ask)["result"].clone();
        w.apply(&format!("{key}-answer"),"worker-b",json!({"operation":"answer","thread":thread,"question":key,"basis":asked["response_basis"],"body":words}));
    }
    let [first, second, own, missing] =
        ["first", "second", "own", "missing"].map(|name| w.directory.path().join(name));
    let mut old = serve(&w, &first, &main, "write");
    fs::copy(&first, &second).unwrap();
    let next = serve(&w, &second, &main, "write");
    let reader = launch(entry(&w, "127.0.0.1:0", &own, "worker-a", &main, "read"));
    let check = |target: &str, token: &Path, rest: &[&str], says: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "mcp-check", target])
            .arg(token)
            .args(rest)
            .output()
            .unwrap();
        let said = String::from_utf8([output.stdout, output.stderr].concat()).unwrap();
        assert_eq!(
            (output.status.success(), said.contains(says)),
            (says.contains("status confirmed"), true),
            "{target} {rest:?}: {said}"
        );
    };
    let (here, there) = ("Local MCP", "Fixed-address MCP");
    let confirmed = |place: &str| {
        format!("{place} initialize, tools/list and status confirmed on installed executable")
    };
    let (direct, fixed) = (confirmed(here), confirmed(there));
    let (a, b, c) = (local(&old.url), local(&next.url), local(&reader.url));
    for (target, token, rest, says) in [
        (a, &first, &[&*main, "write", "worker-b"][..], &*direct),
        (&*old.url, &first, &[&*main, "write", "worker-b"], &fixed),
        (&*old.url, &first, &[&*main, "read"], "expected read mode"),
        (&*old.url, &first, &[&*main], &fixed),
        (&*old.url, &first, &[&*other], "expected thread and board"),
        (b, &first, &[&*main, "write"], &direct),
        (c, &own, &[&*main, "read", "worker-a"], &direct),
        (c, &own, &[&*main, "read", "worker-b"], "viewer differs"),
        (a, &first, &[&*main, "read"], "expected read mode"),
        (c, &own, &[&*main, "write"], "expected write mode"),
        (a, &first, &[&*main, "all"], "read or write"),
        (a, &first, &[&*other, "write"], "expected thread and board"),
        (c, &own, &[&*other, "read"], "expected thread and board"),
        (a, &first, &[&*main, "write", "worker-a"], "viewer differs"),
        (c, &first, &[&*main], "refused authorization"),
        (&*reader.url, &first, &[&*main], "refused authorization"),
        (
            "https://ac.example.com/mcp",
            &missing,
            &[&*main],
            "owner-only MCP token file",
        ),
        (
            "http://ac.example.com/mcp",
            &missing,
            &[&*main],
            "Use a loopback MCP listening address",
        ),
    ] {
        check(target, token, rest, says);
    }
    check(
        &w.endpoint.replace("agent-company", "mcp"),
        &first,
        &[&main],
        "fixed address did not answer",
    );

    let token = fs::read_to_string(&first).unwrap();
    let mut quote =
        json!({"conversation":"provider/example","event":"u1","revision":"1","text":"Lost reply"});
    let body = tool("record_statement", quote.clone());
    let before = comments(&w);
    let mut unread = paused(&old.url, &bearer(&token), &body);
    unread.write_all(body.as_bytes()).unwrap();
    let asked = Instant::now();
    while comments(&w) == before {
        assert!(asked.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(old.said().contains("mcp tools/call status"));
    check(&old.url, &first, &[&main], "fixed address did not answer");
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let identity = json!([main, "record_statement", ["provider/example", "u1", "1"]]);
    let digest = Sha256::digest(serde_json::to_vec(&identity).unwrap());
    let digest: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    let stored: String = db
        .query_row(
            "SELECT receipt FROM workspace_requests WHERE key=?1",
            [format!("mcp-{digest}")],
            |row| row.get(0),
        )
        .unwrap();
    let stored: Value = serde_json::from_str(&stored).unwrap();
    assert_eq!(stored["actor"], "worker-b");
    assert_eq!(stored["key"], format!("mcp-{digest}"));
    let posted = w.show()["comments"].clone();
    let named = posted.as_array().unwrap().iter();
    let named = named.filter(|c| c["id"] == stored["result"]["comment"]);
    assert_eq!(named.count(), 1, "{stored}");
    for _ in 0..2 {
        let (failed, receipt) = call(&next.url, &token, "record_statement", quote.clone());
        assert!(!failed, "{receipt}");
        assert_eq!(serde_json::from_str::<Value>(&receipt).unwrap(), stored);
    }
    quote["text"] = json!("Different");
    let (failed, refused) = call(&next.url, &token, "record_statement", quote);
    assert!(failed && refused.contains("different input"), "{refused}");
    assert_eq!(comments(&w), before + 1);

    let (failed, decisions) = call(&next.url, &token, "decisions", json!({}));
    assert!(!failed && !decisions.contains("theirs"), "{decisions}");
    let decisions: Value = serde_json::from_str(&decisions).unwrap();
    assert_eq!(decisions.as_array().unwrap().len(), 1, "{decisions}");
    assert_eq!(decisions[0]["question"]["id"], "ours");
    let answer = &decisions[0]["answer"];
    assert_eq!(answer["id"], "ours-answer");
    assert_eq!(answer["body"], "Whole first use");
    assert_eq!(answer["actor"], "worker-b");
    let mut next = next;
    assert!(next.said().contains("mcp tools/call status"));
}
