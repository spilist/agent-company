use super::*;

#[test]
fn an_edited_reviewer_receipt_matches_the_displayed_comment_on_replay() {
    let f = fixture();
    let peer = f.root.join("peer-store");
    std::fs::create_dir_all(&peer).unwrap();
    let commit = format!("commit:{}", f.head);
    for (id, store) in [("reviewer-edited-local", &f.w.store), ("reviewer-edited-peer", &peer)] {
        let args = ["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap(), "--id", id];
        let first = reviewer_at(&f, store, &f.w.endpoint, &args);
        assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
        assert_eq!(success_json(&first)["receipt"], id);
        let view = f.w.show();
        let original = view["comments"].as_array().unwrap().iter().find(|c| c["id"] == id).unwrap()["body"].as_str().unwrap();
        f.w.apply(&format!("edit-{id}"), "worker-a", json!({
            "operation":"amend","thread":"ws-request-task","comment":id,
            "body":format!("{original}\nFollow-up from the author.")
        }));
        let view = f.w.show();
        let edited = view["comments"].as_array().unwrap().iter().find(|c| c["id"] == id).unwrap();
        assert_eq!(edited["amended"]["original"], original);
        let row = view["reviewers"].as_array().unwrap().iter().find(|r| r["id"] == id).unwrap();
        assert_eq!(row["status"], "failed");
        assert_eq!(row["verified"], false);
        let replay = reviewer_at(&f, store, &f.w.endpoint, &args);
        assert!(!replay.status.success(), "a changed visible receipt cannot remain verified on replay");
        let result = success_json(&replay);
        assert_eq!(result["status"], "failed");
        assert_eq!(result["verified"], false);
        assert_eq!(result["receipt"], Value::Null);
    }
    assert_eq!(std::fs::read_to_string(f.root.join("run-count")).unwrap().lines().count(), 2);
}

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
    std::fs::copy(f.w.store.join("journal.sqlite3"), peer.join("journal.sqlite3")).unwrap();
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

#[test]
fn an_unreadable_endpoint_during_resume_leaves_the_row_unchanged_for_immediate_retry() {
    let f = fixture();
    let commit = format!("commit:{}", f.head);
    let peer = f.root.join("peer-store");
    std::fs::create_dir_all(&peer).unwrap();
    let args = ["codex", "--subject", commit.as_str(), "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-remote-resume-unreadable"];
    assert!(reviewer_at(&f, &peer, &f.w.endpoint, &args).status.success());
    let ledger = rusqlite::Connection::open(peer.join("worker-reviewers.sqlite")).unwrap();
    ledger.execute("UPDATE runs SET status='failed', posted=1, deadline=0, reason='old failure' WHERE id='reviewer-remote-resume-unreadable'", []).unwrap();
    let blind = reviewer_at(&f, &peer, "http://127.0.0.1:1", &args);
    assert!(!blind.status.success());
    assert!(String::from_utf8_lossy(&blind.stderr).contains("확인하지 못함"));
    let (status, deadline, posted): (String, i64, i64) = ledger.query_row(
        "SELECT status, deadline, posted FROM runs WHERE id='reviewer-remote-resume-unreadable'",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    ).unwrap();
    assert_eq!((status.as_str(), deadline, posted), ("failed", 0, 1), "an unreadable resume must not claim or renew the row");
    let healed = reviewer_at(&f, &peer, &f.w.endpoint, &args);
    assert!(healed.status.success(), "{}", String::from_utf8_lossy(&healed.stderr));
    assert_eq!(success_json(&healed)["verified"], true);
    assert_eq!(std::fs::read_to_string(f.root.join("run-count")).unwrap().lines().count(), 1);
}

#[test]
fn a_remote_multipart_failure_is_visible_and_completion_clears_it() {
    let f = fixture();
    let mut big = String::new();
    for i in 0..30000 { big.push_str(if i % 3 == 0 { "가나다" } else { "abc " }); }
    std::fs::write(f.root.join("fake-result"), &big).unwrap();
    let commit = format!("commit:{}", f.head);
    let peer = f.root.join("peer-store");
    std::fs::create_dir_all(&peer).unwrap();
    f.w.apply("reviewer-remote-partial-p2", "worker-a", json!({"operation":"comment","thread":"ws-request-task","body":"occupied part"}));
    let args = ["codex", "--subject", commit.as_str(), "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-remote-partial"];
    let failed = reviewer_at(&f, &peer, &f.w.endpoint, &args);
    assert!(!failed.status.success());
    let out = success_json(&failed);
    assert_eq!(out["status"], "failed");
    assert_eq!(out["receipt"], Value::Null);
    assert!(out["result_parts"].as_u64().unwrap() >= 2);
    let view = f.w.show();
    let row = view["reviewers"].as_array().unwrap().iter().find(|r| r["id"] == "reviewer-remote-partial").unwrap();
    assert_eq!(row["status"], "failed");
    assert_eq!(row["verified"], false);
    let db = rusqlite::Connection::open(f.w.store.join("journal.sqlite3")).unwrap();
    db.execute("DELETE FROM workspace_comments WHERE id='reviewer-remote-partial-p2'", []).unwrap();
    db.execute("DELETE FROM workspace_requests WHERE key='reviewer-remote-partial-p2'", []).unwrap();
    let resumed = reviewer_at(&f, &peer, &f.w.endpoint, &args);
    assert!(resumed.status.success(), "{}", String::from_utf8_lossy(&resumed.stderr));
    assert_eq!(success_json(&resumed)["receipt"], "reviewer-remote-partial");
    assert_eq!(std::fs::read_to_string(f.root.join("run-count")).unwrap().lines().count(), 1);
    let view = f.w.show();
    let row = view["reviewers"].as_array().unwrap().iter().find(|r| r["id"] == "reviewer-remote-partial").unwrap();
    assert_eq!(row["status"], "succeeded");
    assert_eq!(row["verified"], false);
}

#[test]
fn a_peer_reviewer_timeout_is_visible_in_the_endpoint_machines_list() {
    let f = fixture();
    let commit = format!("commit:{}", f.head);
    let peer = f.root.join("peer-store");
    std::fs::create_dir_all(&peer).unwrap();
    std::fs::write(f.root.join("fake-mode"), "sleep").unwrap();
    let args = ["codex", "--subject", commit.as_str(), "--tree", f.repo.to_str().unwrap(), "--seconds", "1", "--id", "reviewer-remote-timeout"];
    let out = reviewer_at(&f, &peer, &f.w.endpoint, &args);
    assert!(!out.status.success());
    let run = success_json(&out);
    assert_eq!(run["status"], "timeout");
    assert_eq!(run["receipt"], Value::Null);
    let view = f.w.show();
    let row = view["reviewers"].as_array().unwrap().iter().find(|r| r["id"] == "reviewer-remote-timeout").unwrap();
    assert_eq!(row["status"], "timeout");
    assert_eq!(row["verified"], false);
    assert!(row["reason"].as_str().unwrap().contains("시간 제한"), "{}", row["reason"]);
}

#[test]
fn an_unrelated_local_journal_does_not_override_the_posting_endpoint_on_replay() {
    let f = fixture();
    let commit = format!("commit:{}", f.head);
    let peer = f.root.join("peer-store");
    std::fs::create_dir_all(&peer).unwrap();
    std::fs::copy(f.w.store.join("journal.sqlite3"), peer.join("journal.sqlite3")).unwrap();
    let args = ["codex", "--subject", commit.as_str(), "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-remote-stale-journal"];
    let first = reviewer_at(&f, &peer, &f.w.endpoint, &args);
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    let again = reviewer_at(&f, &peer, &f.w.endpoint, &args);
    assert!(again.status.success(), "{}", String::from_utf8_lossy(&again.stderr));
    let out = success_json(&again);
    assert_eq!(out["status"], "succeeded");
    assert_eq!(out["verified"], true);
    assert_eq!(out["receipt"], "reviewer-remote-stale-journal");
    assert_eq!(std::fs::read_to_string(f.root.join("run-count")).unwrap().lines().count(), 1);
}

#[test]
fn reviewer_notices_preserve_the_original_and_its_owed_reply() {
    let f = fixture();
    let task = "ws-request-task";
    let peer = f.root.join("peer-store");
    std::fs::create_dir_all(&peer).unwrap();
    let commit = format!("commit:{}", f.head);
    for (id, store, success) in [
        ("reviewer-local-notice", &f.w.store, true),
        ("reviewer-peer-notice", &peer, true),
        ("reviewer-peer-failure", &peer, false),
        ("reviewer-local-failure", &f.w.store, false),
    ] {
        let question = format!("ask-{id}");
        f.w.apply(&question, "commander", json!({"operation":"comment","thread":task,"body":"When will this ship?"}));
        let before = f.w.show();
        let debt = &before["owed_replies"][0];
        assert_eq!(debt["comment"], question);
        f.w.apply(&format!("ack-{id}"), "worker-a", json!({"operation":"acknowledge","thread":task,"comment":question,"digest":debt["digest"]}));
        let before = f.w.show();
        std::fs::write(f.root.join("fake-mode"), if success { "ok" } else { "fail" }).unwrap();
        std::fs::write(f.root.join("fake-result"), "independent evidence\n".repeat(8000)).unwrap();
        let run = reviewer_at(&f, store, &f.w.endpoint, &["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap(), "--id", id]);
        assert_eq!(run.status.success(), success, "{}", String::from_utf8_lossy(&run.stderr));
        let result = success_json(&run);
        assert_eq!(result["comment"], id);
        assert_eq!(result["receipt"].as_str(), success.then_some(id));
        let after = f.w.show();
        assert_eq!(after["owed_replies"], before["owed_replies"], "{id}");
        assert_eq!(after["threads"][0]["basis"], before["threads"][0]["basis"], "{id}");
        let notices = after["comments"].as_array().unwrap().iter().skip(before["comments"].as_array().unwrap().len());
        assert!(notices.clone().count() >= if success { 2 } else { 1 });
        for notice in notices {
            assert_eq!(notice["landing_review"], true);
            assert!(notice["report"].is_null());
        }
        let row = after["reviewers"].as_array().unwrap().iter().find(|r| r["id"] == id).unwrap();
        assert_eq!(row["verified"], store == &f.w.store);
        f.w.apply(&format!("answer-{id}"), "worker-a", json!({"operation":"comment","thread":task,"body":"It ships on Friday."}));
        assert!(f.w.show()["owed_replies"].as_array().unwrap().is_empty());
    }
}

fn unchanged_run(db: &rusqlite::Connection, id: &str) -> String {
    db.query_row(
        "SELECT json_array(status,reason,comment,updated_at,posted,deadline,result_sha256,result) FROM runs WHERE id=?1",
        [id], |row| row.get(0),
    ).unwrap()
}

fn unconfirmed(out: &std::process::Output) {
    assert!(!out.status.success());
    let value = success_json(out);
    assert_eq!(value["verified"], false);
    assert_eq!(value["receipt"], Value::Null);
    assert_eq!(value["comment"], Value::Null);
    assert!(String::from_utf8_lossy(&out.stderr).contains("확인하지 못함"));
}

#[test]
fn a_reviewer_retry_cannot_move_a_receipt_to_a_different_reachable_workspace() {
    let f = fixture();
    let other = Workspace::new();
    other.open();
    let peer = f.root.join("peer-store");
    std::fs::create_dir_all(&peer).unwrap();
    let commit = format!("commit:{}", f.head);
    for (from, to, id) in [(&f.w, &other, "reviewer-from-a"), (&other, &f.w, "reviewer-from-b")] {
        let args = ["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap(), "--id", id];
        let call = |endpoint: &str, key: &Path| reviewer_using(&f, &peer, endpoint, key, &args);
        let origin = from.credential("worker-a");
        let first = call(&from.endpoint, &origin);
        assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
        assert_eq!(success_json(&first)["receipt"], id);
        let db = rusqlite::Connection::open(peer.join("worker-reviewers.sqlite")).unwrap();
        let before = unchanged_run(&db, id);
        let from_before = from.show();
        let to_before = to.show();
        let wrong = call(&to.endpoint, &to.credential("worker-a"));
        assert_eq!(unchanged_run(&db, id), before, "a reachable workspace did not receive the original result");
        assert_eq!(to.show()["comments"], to_before["comments"]);
        assert_eq!(to.show()["owed_replies"], to_before["owed_replies"]);
        unconfirmed(&wrong);
        assert_eq!(success_json(&wrong)["status"], "succeeded");
        unconfirmed(&call(&from.endpoint, &f.root.join("missing.key")));
        assert_eq!(unchanged_run(&db, id), before);
        let again = call(&format!("{}/", from.endpoint), &origin);
        assert!(again.status.success(), "{}", String::from_utf8_lossy(&again.stderr));
        assert_eq!(success_json(&again)["receipt"], id);
        assert_eq!(success_json(&again)["verified"], true);
        assert_eq!(from.show()["comments"], from_before["comments"]);
        assert_eq!(unchanged_run(&db, id), before);
    }
    assert_eq!(std::fs::read_to_string(f.root.join("run-count")).unwrap().lines().count(), 2);
}

#[test]
fn a_foreign_retry_cannot_reconcile_prune_or_repost_a_stale_reviewer_result() {
    let f = fixture();
    let other = Workspace::new();
    other.open();
    let peer = f.root.join("peer-store");
    std::fs::create_dir_all(&peer).unwrap();
    let commit = format!("commit:{}", f.head);
    let id = "reviewer-recovery-endpoint";
    let args = ["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap(), "--id", id];
    let local = || reviewer_at(&f, &peer, &f.w.endpoint, &args);
    let foreign = || reviewer_using(&f, &peer, &other.endpoint, &other.credential("worker-a"), &args);
    assert!(local().status.success());
    let db = rusqlite::Connection::open(peer.join("worker-reviewers.sqlite")).unwrap();
    let other_before = other.show();
    let check = || {
        let before = unchanged_run(&db, id);
        let out = foreign();
        assert_eq!(unchanged_run(&db, id), before);
        assert_eq!(other.show()["comments"], other_before["comments"]);
        unconfirmed(&out);
    };
    db.execute("UPDATE runs SET status='posting',posted=0,deadline=0 WHERE id=?1", [id]).unwrap();
    check();
    assert_eq!(success_json(&local())["receipt"], id);
    db.execute("UPDATE runs SET at=1 WHERE id=?1", [id]).unwrap();
    check();
    db.execute("UPDATE runs SET result='changed' WHERE id=?1", [id]).unwrap();
    check();
    assert_eq!(std::fs::read_to_string(f.root.join("run-count")).unwrap().lines().count(), 1);
}

#[test]
fn an_unbound_reviewer_run_only_replays_a_complete_receipt_read_only() {
    let f = fixture();
    let other = Workspace::new();
    other.open();
    let peer = f.root.join("peer-store");
    std::fs::create_dir_all(&peer).unwrap();
    let commit = format!("commit:{}", f.head);
    let id = "reviewer-before-binding";
    let call = |w: &Workspace, run_id: &str| {
        let args = ["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap(), "--id", run_id];
        reviewer_using(&f, &peer, &w.endpoint, &w.credential("worker-a"), &args)
    };
    assert!(call(&f.w, id).status.success());
    let db = rusqlite::Connection::open(peer.join("worker-reviewers.sqlite")).unwrap();
    db.execute_batch("DROP TABLE run_destinations").unwrap();
    let original = unchanged_run(&db, id);
    let from = f.w.show();
    let to = other.show();
    unconfirmed(&call(&other, id));
    let again = call(&f.w, id);
    assert!(again.status.success());
    assert_eq!(success_json(&again)["receipt"], id);
    assert_eq!(unchanged_run(&db, id), original);
    assert_eq!(db.query_row("SELECT COUNT(*) FROM sqlite_schema WHERE name='run_destinations'", [], |row| row.get::<_,i64>(0)).unwrap(), 0);
    assert!(call(&f.w, "reviewer-after-binding").status.success());
    assert_eq!(db.query_row("SELECT id FROM run_destinations", [], |row| row.get::<_, String>(0)).unwrap(), "reviewer-after-binding");
    unconfirmed(&call(&other, id));
    assert_eq!(unchanged_run(&db, id), original);
    db.execute("UPDATE runs SET status='posting',deadline=0,posted=0 WHERE id=?1", [id]).unwrap();
    let interrupted = unchanged_run(&db, id);
    unconfirmed(&call(&other, id));
    unconfirmed(&call(&f.w, id));
    assert_eq!(unchanged_run(&db, id), interrupted);
    assert_eq!(other.show()["comments"], to["comments"]);
    assert_eq!(f.w.show()["comments"].as_array().unwrap().len(), from["comments"].as_array().unwrap().len() + 1);
    assert_eq!(std::fs::read_to_string(f.root.join("run-count")).unwrap().lines().count(), 2);
}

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

/// The scoped read is the same boundary as the reader's ordinary state: a controller notice that
/// state hides from the commander stays hidden, another reader keeps it, and the amended receipt
/// shows its current body in both.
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
