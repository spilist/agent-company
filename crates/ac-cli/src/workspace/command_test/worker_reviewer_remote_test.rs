use super::*;

#[test]
fn a_remote_reviewer_replays_its_success_against_the_endpoint_that_took_the_post() {
    let f = fixture();
    let commit = format!("commit:{}", f.head);
    // The reviewer ledger lives on this peer; the workspace journal lives behind the endpoint.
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
    // A remote body that really differs is still refused.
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
