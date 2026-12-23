use super::*;

#[test]
fn linked_from_reads_each_current_mention_and_the_pages() {
    let w = Workspace::new();
    w.accepted();
    w.apply("page", "worker-a", w.proposal("Recovery result", None));
    w.apply("publication", "commander", w.publish("page"));
    let say = |key: &str, body: &str| {
        w.apply(
            key,
            "commander",
            json!({"operation":"comment","thread":"ws-request-task","body":body}),
        );
    };
    say("lower", "the recovery result is not named here");
    say("named", "Read Recovery result first.");
    say("dropped", "Recovery result was named here.");
    let digest = |id: &str| {
        let shown = w.show();
        let rows = shown["comments"].as_array().unwrap();
        rows.iter().find(|c| c["id"] == id).unwrap()["source"]["snapshot"].clone()
    };
    w.apply("amended", "commander", json!({"operation":"amend","thread":"ws-request-task","comment":"dropped","body":"Nothing is named.","expected_digest":digest("dropped")}));
    let find = |query: &str| -> Vec<String> {
        let (status, body) = read_headers(&w, "commander", &format!("find?{query}"), &[]);
        assert_eq!(status, 200);
        let found: Value = serde_json::from_slice(&body).unwrap();
        let rows = found["matches"].as_array().unwrap().iter();
        rows.map(|row| {
            row["id"]
                .as_str()
                .or(row["page"].as_str())
                .unwrap()
                .to_owned()
        })
        .collect()
    };
    assert_eq!(find("text=recovery%20result"), ["lower"]);
    let linked = find("text=Recovery%20result&links=all");
    assert!(linked.contains(&"named".to_owned()), "{linked:?}");
    assert!(
        !linked.iter().any(|id| id == "lower" || id == "dropped"),
        "{linked:?}"
    );
    let content = w.proposal("Recovery result", None)["markdown"]
        .as_str()
        .unwrap()
        .to_owned();
    let word = content
        .split_whitespace()
        .last()
        .unwrap()
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_owned();
    assert_eq!(find(&format!("text={word}&links=pages")), ["publication"]);
}

#[test]
fn the_latest_reply_is_an_ordinary_one_behind_a_relay_and_its_answer() {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    for (key, actor) in [
        ("early", "worker-a"),
        ("newest", "worker-a"),
        ("mcp-one", "worker-a"),
        ("told", "worker-a"),
        ("own-1", "commander"),
        ("own-2", "commander"),
    ] {
        w.apply(
            key,
            actor,
            json!({"operation":"comment","thread":thread,"body":format!("Said {key}")}),
        );
    }
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute("UPDATE workspace_comments SET source=json_set(source,'$.record.relay',json('true')) WHERE id='mcp-one'", []).unwrap();
    db.execute("INSERT INTO workspace_message_outcomes(id,thread,source,kind,reference) VALUES ('told',?1,'mcp-one','answered','told')", [&thread]).unwrap();
    let (status, body) = read_headers(
        &w,
        "commander",
        "state",
        &[("ac-view", "board"), ("ac-refresh", "1")],
    );
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    let screen: Value = serde_json::from_slice(&body).unwrap();
    let shown: Vec<&str> = screen["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["id"].as_str())
        .collect();
    for id in ["newest", "mcp-one", "told"] {
        assert!(shown.contains(&id), "{id} in {shown:?}");
    }
}

#[test]
fn a_change_is_sent_only_to_the_reader_of_the_answer_it_starts_from() {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    let read = |actor: &str, base: &str| -> (String, Value) {
        let headers = [("ac-view", "board"), ("ac-refresh", "1"), ("ac-base", base)];
        let mut response = with_headers(&w, actor, "state", &headers);
        let name = response.headers()["ac-base"].to_str().unwrap().to_owned();
        (name, response.body_mut().read_json().unwrap())
    };
    let (base, whole) = read("commander", "none");
    assert_eq!(whole["screen"], true);
    let body = json!({"operation":"comment","thread":thread,"body":"One more"});
    w.apply("one-more", "commander", body);
    assert_eq!(read("worker-a", &base).1["screen"], true);
    let (next, changed) = read("commander", &base);
    assert!(changed["change"]["o"]["comments"].is_object(), "{changed}");
    assert_ne!(next, base);
}

#[test]
fn the_rest_of_the_board_follows_recent_as_a_change() {
    let w = Workspace::new();
    w.open();
    let other = json!({"operation":"discuss","target":{"kind":"main"},"body":"A worker's own matter","session":null});
    w.apply("other", "commander", other);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_comments SET actor='worker-a' WHERE body='A worker''s own matter'",
        [],
    )
    .unwrap();
    let read = |scope: &str, base: &str| -> (String, Value) {
        let mut headers = vec![("ac-view", "board"), ("ac-refresh", "1"), ("ac-base", base)];
        headers.extend((!scope.is_empty()).then_some(("ac-scope", scope)));
        let mut response = with_headers(&w, "commander", "state", &headers);
        let name = response.headers()["ac-base"].to_str().unwrap().to_owned();
        (name, response.body_mut().read_json().unwrap())
    };
    let whole = read("", "none").1;
    let (base, recent) = read("recent", "none");
    let count = |view: &Value| view["threads"].as_array().unwrap().len();
    assert_eq!((count(&whole), count(&recent)), (2, 1));
    assert_eq!(recent["own_messages"], true);
    assert_eq!(recent["terminal"], whole["terminal"]);
    assert!(recent.get("scope").is_none() && recent.get("wiki").is_none());
    let rest = &read("", &base).1["change"]["o"];
    assert_eq!(rest["wiki"]["v"], whole["wiki"]);
    assert!(rest["threads"].is_object() && rest.get("terminal").is_none());
}
