use super::*;

#[test]
fn a_non_task_thread_receipt_uses_a_narrow_thread_view() {
    let f = fixture();
    std::fs::write(f.root.join("fake-result"), "x".repeat(130_000)).unwrap();
    let thread = f.w.apply("review-other-thread", "commander", json!({"operation":"discuss","target":{"kind":"main"},"body":"Review this independent conversation", "session":"worker-a"}))["result"]["thread"].as_str().unwrap().to_owned();
    let commit = format!("commit:{}", f.head);
    let peer = f.root.join("peer-scoped");
    std::fs::create_dir_all(&peer).unwrap();
    let out = reviewer_on_thread(&f, &peer, &f.w.endpoint, &f.w.credential("worker-a"), &thread, &["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-other-thread"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(success_json(&out)["receipt"], "reviewer-other-thread");
    assert!(success_json(&out)["result_parts"].as_u64().unwrap() >= 2);
    let start = std::time::Instant::now();
    let key = std::fs::read_to_string(f.w.credential("commander")).unwrap();
    let mut response = ureq::get(format!("{}/api/state?thread={thread}", f.w.endpoint))
        .header("authorization", format!("Bearer {}", key.trim()))
        .header("accept-encoding", "identity")
        .call().unwrap();
    let bytes = response.body_mut().read_to_string().unwrap();
    eprintln!("thread read: {} bytes in {:?}", bytes.len(), start.elapsed());
    let view: Value = serde_json::from_str(&bytes).unwrap();
    assert_eq!(view["thread"], thread);
    let comments = view["comments"].as_array().unwrap();
    assert!(comments.iter().any(|c| c["id"] == "reviewer-other-thread"));
    assert!(comments.iter().all(|c| c["thread"] == thread));
    assert!(view.get("journal").is_none());
}

#[test]
fn a_thread_read_shows_each_reader_the_comments_of_its_ordinary_state() {
    let f = fixture();
    let thread = f.w.apply("review-parity-thread", "commander", json!({"operation":"discuss","target":{"kind":"main"},"body":"Review this conversation", "session":"worker-a"}))["result"]["thread"].as_str().unwrap().to_owned();
    let commit = format!("commit:{}", f.head);
    let peer = f.root.join("peer-parity");
    std::fs::create_dir_all(&peer).unwrap();
    let out = reviewer_on_thread(&f, &peer, &f.w.endpoint, &f.w.credential("worker-a"), &thread, &["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-parity"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let original = f.w.show()["comments"].as_array().unwrap().iter().find(|c| c["id"] == "reviewer-parity").unwrap()["body"].as_str().unwrap().to_owned();
    f.w.apply("amend-parity", "worker-a", json!({"operation":"amend","thread":thread,"comment":"reviewer-parity","body":format!("{original}\nFollow-up from the author.")}));
    let db = rusqlite::Connection::open(f.w.store.join("journal.sqlite3")).unwrap();
    for (id, body) in [("premortem-parity", "Premortem notice"), ("controller-parity", "Controller notice")] {
        db.execute_batch(&format!(
            "CREATE TEMP TABLE copy AS SELECT * FROM workspace_comments WHERE id='reviewer-parity';
             UPDATE copy SET sequence=(SELECT MAX(sequence)+1 FROM workspace_comments), id='{id}', actor='controller', body='{body}';
             INSERT INTO workspace_comments SELECT * FROM copy; DROP TABLE copy;"
        )).unwrap();
    }
    let rows = |comments: &[Value]| -> Vec<Value> {
        comments.iter().filter(|c| c["thread"] == thread.as_str()).map(|c| json!([c["id"], c["actor"], c["body"], c["amended"], c["thread"]])).collect()
    };
    let ids = |rows: &[Value]| -> Vec<String> { rows.iter().map(|r| r[0].as_str().unwrap().to_owned()).collect() };
    for (reader, premortem) in [("commander", false), ("worker-a", true)] {
        let key = std::fs::read_to_string(f.w.credential(reader)).unwrap();
        let scoped: Value = ureq::get(format!("{}/api/state?thread={thread}", f.w.endpoint))
            .header("authorization", format!("Bearer {}", key.trim()))
            .call().unwrap().body_mut().read_json().unwrap();
        assert_eq!(scoped["thread"], thread);
        let scoped = scoped["comments"].as_array().unwrap();
        assert!(scoped.iter().all(|c| c["thread"] == thread.as_str()), "{reader}: only this conversation");
        let scoped = rows(scoped);
        let ordinary = rows(f.w.show_as(reader)["comments"].as_array().unwrap());
        assert_eq!(scoped, ordinary, "{reader} reads the same comments both ways");
        let shown = ids(&scoped);
        assert_eq!(shown.contains(&"premortem-parity".to_owned()), premortem, "{reader}: {shown:?}");
        assert!(shown.contains(&"controller-parity".to_owned()), "{reader}: {shown:?}");
        let receipt = scoped.iter().find(|r| r[0] == "reviewer-parity").unwrap();
        assert!(receipt[2].as_str().unwrap().ends_with("Follow-up from the author."), "{reader}: {receipt}");
        assert_eq!(receipt[3]["original"], original.as_str());
    }
}
