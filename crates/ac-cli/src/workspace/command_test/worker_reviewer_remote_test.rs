use super::*;

#[test]
fn a_remote_reviewer_replays_its_success_against_the_endpoint_that_took_the_post() {
    let f = fixture();
    let commit = format!("commit:{}", f.head);
    let peer = f.root.join("peer-store");
    std::fs::create_dir_all(&peer).unwrap();
    let args = ["codex", "--subject", commit.as_str(), "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-remote-replay"];
    let first = reviewer_at(&f, &peer, &f.w.endpoint, &args);
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    assert!(!peer.join("journal.sqlite3").exists(), "the peer must not hold the workspace journal");
    let again = reviewer_at(&f, &peer, &f.w.endpoint, &args);
    assert!(again.status.success(), "remote replay must stay a success: {}", String::from_utf8_lossy(&again.stderr));
    let out = success_json(&again);
    assert_eq!(out["status"], "succeeded");
    assert_eq!(out["verified"], true);
    assert_eq!(out["receipt"], "reviewer-remote-replay");
    assert_eq!(std::fs::read_to_string(f.root.join("run-count")).unwrap().lines().count(), 1);
    let db = rusqlite::Connection::open(peer.join("worker-reviewers.sqlite")).unwrap();
    let status: String = db.query_row("SELECT status FROM runs WHERE id='reviewer-remote-replay'", [], |r| r.get(0)).unwrap();
    assert_eq!(status, "succeeded");
    let db = rusqlite::Connection::open(f.w.store.join("journal.sqlite3")).unwrap();
    db.execute("UPDATE workspace_comments SET body = replace(body, 'fake result', 'tampered result') WHERE id='reviewer-remote-replay'", []).unwrap();
    let tampered = reviewer_at(&f, &peer, &f.w.endpoint, &args);
    assert!(!tampered.status.success());
    assert_eq!(success_json(&tampered)["status"], "failed");
}

#[test]
fn an_unreadable_endpoint_does_not_turn_a_success_into_a_failure() {
    let f = fixture();
    let commit = format!("commit:{}", f.head);
    let peer = f.root.join("peer-store");
    std::fs::create_dir_all(&peer).unwrap();
    let args = ["codex", "--subject", commit.as_str(), "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-unreadable"];
    let first = reviewer_at(&f, &peer, &f.w.endpoint, &args);
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    let comments_before = f.w.show()["comments"].as_array().unwrap().len();
    let blind = reviewer_at(&f, &peer, "http://127.0.0.1:1", &args);
    assert!(!blind.status.success(), "an unverified replay must not look like a verified success");
    let stderr = String::from_utf8_lossy(&blind.stderr);
    assert!(stderr.contains("확인하지 못함"), "{stderr}");
    assert!(!stderr.contains("찾을 수 없거나 내용이 다름"), "unreadable is not an integrity finding: {stderr}");
    let out = success_json(&blind);
    assert_eq!(out["status"], "succeeded");
    assert_eq!(out["verified"], false);
    assert_eq!(out["receipt"], Value::Null);
    let db = rusqlite::Connection::open(peer.join("worker-reviewers.sqlite")).unwrap();
    let status: String = db.query_row("SELECT status FROM runs WHERE id='reviewer-unreadable'", [], |r| r.get(0)).unwrap();
    assert_eq!(status, "succeeded", "an unread comment is not evidence of change");
    assert_eq!(f.w.show()["comments"].as_array().unwrap().len(), comments_before, "no integrity comment may be posted");
    let healed = reviewer_at(&f, &peer, &f.w.endpoint, &args);
    assert!(healed.status.success(), "{}", String::from_utf8_lossy(&healed.stderr));
    assert_eq!(success_json(&healed)["verified"], true);
    assert_eq!(std::fs::read_to_string(f.root.join("run-count")).unwrap().lines().count(), 1);
}

#[test]
fn a_remote_replay_whose_comment_is_gone_is_an_integrity_failure() {
    let f = fixture();
    let commit = format!("commit:{}", f.head);
    let peer = f.root.join("peer-store");
    std::fs::create_dir_all(&peer).unwrap();
    let args = ["codex", "--subject", commit.as_str(), "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-remote-gone"];
    assert!(reviewer_at(&f, &peer, &f.w.endpoint, &args).status.success());
    let db = rusqlite::Connection::open(f.w.store.join("journal.sqlite3")).unwrap();
    db.execute("DELETE FROM workspace_comments WHERE id='reviewer-remote-gone'", []).unwrap();
    let again = reviewer_at(&f, &peer, &f.w.endpoint, &args);
    assert!(!again.status.success());
    assert_eq!(success_json(&again)["status"], "failed");
    assert_eq!(success_json(&again)["receipt"], Value::Null);
}

#[test]
fn a_stale_remote_posting_row_with_its_comment_gone_never_issues_a_verified_receipt() {
    let f = fixture();
    let commit = format!("commit:{}", f.head);
    let peer = f.root.join("peer-store");
    std::fs::create_dir_all(&peer).unwrap();
    let args = ["codex", "--subject", commit.as_str(), "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-remote-stale"];
    assert!(reviewer_at(&f, &peer, &f.w.endpoint, &args).status.success());
    let db = rusqlite::Connection::open(f.w.store.join("journal.sqlite3")).unwrap();
    db.execute("DELETE FROM workspace_comments WHERE id='reviewer-remote-stale'", []).unwrap();
    let ledger = rusqlite::Connection::open(peer.join("worker-reviewers.sqlite")).unwrap();
    ledger
        .execute(
            "UPDATE runs SET status='posting', posted=0, deadline=0, reason='old' WHERE id='reviewer-remote-stale'",
            [],
        )
        .unwrap();
    let again = reviewer_at(&f, &peer, &f.w.endpoint, &args);
    assert!(!again.status.success(), "{}", String::from_utf8_lossy(&again.stderr));
    let out = success_json(&again);
    assert_eq!(out["status"], "failed");
    assert_eq!(out["receipt"], Value::Null);
    let db = rusqlite::Connection::open(f.w.store.join("journal.sqlite3")).unwrap();
    let present: i64 = db
        .query_row(
            "SELECT count(*) FROM workspace_comments WHERE id='reviewer-remote-stale'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(present, 0, "a cached request receipt must not stand in for the missing comment");
    let status: String = ledger
        .query_row(
            "SELECT status FROM runs WHERE id='reviewer-remote-stale'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(status, "failed");
    assert_eq!(std::fs::read_to_string(f.root.join("run-count")).unwrap().lines().count(), 1);
}

#[test]
fn automatic_reviewer_selection_works_on_a_peer_without_the_workspace_journal() {
    let f = fixture();
    let stand = Overlord::start(&f.w, vec![]);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    stand.quotas(json!({"accounts":[{
        "id":"codex:1a40d318853e04e906f7",
        "provider":"codex",
        "updated_at":now,
        "windows":[{"remaining":10}]
    }]}));
    let base = std::fs::read_to_string(f.root.join("overlord")).unwrap();
    let config = f.root.join(".config/agent-company");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(
        config.join("workspace.env"),
        format!("AC_OVERLORD={base}\nAC_WORKER_PROFILE_CODEX=-\n"),
    )
    .unwrap();
    let commit = format!("commit:{}", f.head);
    let peer = f.root.join("peer-store");
    std::fs::create_dir_all(&peer).unwrap();
    let args = ["--subject", commit.as_str(), "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-remote-auto"];
    let out = reviewer_at(&f, &peer, &f.w.endpoint, &args);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(!peer.join("journal.sqlite3").exists());
    let run = success_json(&out);
    assert_eq!(run["status"], "succeeded");
    assert_eq!(run["agent"], "codex");
    assert_eq!(run["account"], "codex:1a40d318853e04e906f7");
    assert_eq!(run["profile"], Value::Null);
    assert_eq!(run["verified"], true);
    assert_eq!(run["receipt"], "reviewer-remote-auto");
    assert_eq!(std::fs::read_to_string(f.root.join("run-count")).unwrap().lines().count(), 1);
    let db = rusqlite::Connection::open(f.w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "INSERT INTO workspace_settings(key,value) VALUES('seat_loop_skip_codex',1) ON CONFLICT(key) DO UPDATE SET value=1",
        [],
    )
    .unwrap();
    let skipped = reviewer_at(
        &f,
        &peer,
        &f.w.endpoint,
        &["--subject", commit.as_str(), "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-remote-auto-skipped"],
    );
    assert!(!skipped.status.success());
    assert_eq!(std::fs::read_to_string(f.root.join("run-count")).unwrap().lines().count(), 1);
}
