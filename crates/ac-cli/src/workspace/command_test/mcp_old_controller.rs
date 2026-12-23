use super::*;
use axum::extract::Request;
use std::sync::{Arc, Mutex};

/// A controller that gives each reply once, in order, and keeps the requests it was sent.
fn scripted(replies: Vec<String>) -> (tokio::runtime::Runtime, String, Arc<Mutex<Vec<String>>>) {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let listener = runtime
        .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
        .unwrap();
    let endpoint = format!("http://{}/agent-company", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(vec![]));
    let kept = asked.clone();
    let app = axum::Router::new().fallback(move |request: Request| {
        let mut kept = kept.lock().unwrap();
        let view = request
            .headers()
            .get("ac-view")
            .map(|v| v.to_str().unwrap());
        kept.push(format!("{} {} {view:?}", request.method(), request.uri()));
        let reply = replies.get(kept.len() - 1).cloned().expect("another reply");
        async move { ([("content-type", "application/json")], reply) }
    });
    runtime.spawn(async move { axum::serve(listener, app).await.unwrap() });
    (runtime, endpoint, asked)
}

#[test]
fn an_entry_started_with_an_old_controller_asks_for_the_upgrade_and_recovers_after_it() {
    let mut w = Workspace::new();
    let main = start(&w);
    let token = w.directory.path().join("controller.token");
    let old = json!({"threads":[{"id":main}],"journal":{"tasks":[]}}).to_string();
    let mut status = json!({"status":{"thread":{"id":main},"frames":[],"interpretations":[],"board":["known"],"viewer":"worker-b"}});
    let old_status = status.to_string();
    status["status"]["wip"] = json!({"max_open_goals":5,"open_goals":0,"full":false});
    status["status"]["open_goals"] = json!([]);
    status["status"]["recent_proposals"] = json!([]);
    let good = status.to_string();
    let (_runtime, endpoint, asked) = scripted(vec![
        old.clone(),
        old,
        old_status.clone(),
        old_status.clone(),
        old_status,
        good.clone(),
        good,
    ]);
    let real = std::mem::replace(&mut w.endpoint, endpoint);
    let first = serve(&w, &token, &main, "read");
    let address = first.url.replace("http://", "").replace("/mcp", "");
    let reopened = || entry(&w, &address, &token, "worker-b", &main, "read");
    let (second, third) = (reopened(), reopened());
    w.endpoint = real;
    let bearer = fs::read_to_string(&token).unwrap();
    let ask = |entry: &Entry, tool: &str, arguments: Value, fails: bool, says: &str| {
        let (failed, said) = call(&entry.url, &bearer, tool, arguments);
        assert!(failed == fails && said.contains(says), "{tool}: {said}");
    };
    let upgrade = "upgrade the workspace controller";
    ask(
        &first,
        "status",
        json!({"unexpected":true}),
        true,
        "Expected exactly",
    );
    ask(&first, "evidence", json!({}), true, upgrade);
    ask(&first, "decisions", json!({}), true, upgrade);
    let row = report(&w, &address, &token, &main, None);
    assert_eq!(row["level"], "attention");
    let summary = row["summary"].as_str().unwrap();
    assert!(
        summary.contains("Upgrade the workspace controller, restart the bridge"),
        "{summary}"
    );
    // A check no one owns tells main at once.
    let notes = crate::duty::posts_by(&w, "worker-a");
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0]["thread"], "main-operations-thread");
    assert!(notes[0]["body"].as_str().unwrap().contains(summary));
    drop(first);
    let previous = launch(second);
    ask(&previous, "status", json!({}), true, upgrade);
    ask(&previous, "status", json!({"board":"full"}), false, "known");
    drop(previous);
    let _recovered = launch(third);
    let row = report(&w, &address, &token, &main, None);
    assert_eq!(row["level"], "ok", "{row}");
    let reads = [
        "summary",
        "evidence",
        "decisions",
        "summary",
        "",
        "summary",
        "summary",
    ];
    let expected = reads.map(|read| {
        let read = if read.is_empty() {
            read.to_owned()
        } else {
            format!("&read={read}")
        };
        format!("GET /agent-company/api/state?status={main}{read} Some(\"look\")")
    });
    assert_eq!(*asked.lock().unwrap(), expected);
}
