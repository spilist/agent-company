use super::*;

#[test]
fn report_malformed_gate_shapes_are_refused_with_the_shape() {
    let w = Workspace::new();
    w.open();
    let pickup = w.apply(
        "pickup-shape",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    let sortie = pickup["result"]["key"].as_str().unwrap().to_owned();
    let basis = w.basis();
    for (key, gate) in [
        ("shape-string", json!("pass")),
        ("shape-sequence", json!(["pass", "x"])),
        ("shape-no-obs", json!({"status": "pass"})),
        (
            "shape-no-status",
            json!({"observation": "cargo xtask verify passed"}),
        ),
        ("shape-empty", json!({})),
        (
            "shape-bad-status",
            json!({"status": "passed", "observation": "cargo xtask verify passed"}),
        ),
    ] {
        let out = w
            .command(
                key,
                "worker-a",
                json!({"operation":"report","gate":gate,"task":"ws-request-task","expected":basis,"sortie":sortie,"summary":"Shape.","evidence":[{"reference":"fixture","observation":"Done."}]}),
            )
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "{key}");
        let err = String::from_utf8_lossy(&out.stdout).to_string()
            + &String::from_utf8_lossy(&out.stderr);
        assert!(
            err.contains("cargo xtask verify passed"),
            "{key} must show the shape: {err}"
        );
        assert!(
            err.contains("observation"),
            "{key} must show the shape: {err}"
        );
    }
}

#[test]
fn verdict_comment_posted_once_per_report_and_revision() {
    let w = Workspace::new();
    w.open();
    let first = w.apply(
        "d-first-take",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    let sortie1 = first["result"]["key"].as_str().unwrap().to_owned();
    w.apply("d-first-report", "worker-a", json!({"operation":"report","gate":{"status":"pass","observation":"cargo xtask verify passed"},"task":"ws-request-task","expected":w.basis(),"sortie":sortie1,"summary":"First try.","evidence":[{"reference":"fixture","observation":"First."}]}));
    w.apply("d-reject", "commander", json!({"operation":"assess","task":"ws-request-task","expected":w.basis(),"report":"ws-d-first-report","verdict":"reject","summary":"Needs dedup.","evidence":[{"reference":"consumer","observation":"Rejected."}]}));
    let verdict_comments = |view: &Value| -> usize {
        view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["id"].as_str().is_some_and(|s| s.ends_with("-verdict")))
            .count()
    };
    let unroute = |key: &str, w: &Workspace| {
        let generation = w.show()["threads"][0]["generation"].as_u64().unwrap();
        w.apply(key, "commander", json!({"operation":"assign","thread":"ws-request-task","generation":generation,"expected":w.basis(),"session":null,"reason":"Free"}));
    };
    unroute("d-unroute1", &w);
    let second = w.apply(
        "d-second-take",
        "worker-b",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    assert!(!second["result"]["verdict"].is_null());
    assert_eq!(second["result"]["verdict"]["verdict_consumer"], "commander");
    assert_eq!(second["result"]["verdict"]["consumer"], "commander");
    assert_eq!(verdict_comments(&w.show()), 1);
    unroute("d-unroute2", &w);
    let third = w.apply(
        "d-third-take",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    assert!(
        !third["result"]["verdict"].is_null(),
        "every take still carries the verdict"
    );
    assert_eq!(
        verdict_comments(&w.show()),
        1,
        "same verdict, same requirements: no second comment"
    );
    w.apply("d-revise", "commander", json!({"operation":"revise","task":"ws-request-task","expected":w.show()["threads"][0]["basis"]["task"]["expected"],"title":"New title","requirements":"New requirements","consumer":"worker-b","reason":"Need new req"}));
    unroute("d-unroute3", &w);
    let fourth = w.apply(
        "d-fourth-take",
        "worker-b",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    let verdict = &fourth["result"]["verdict"];
    assert!(!verdict.is_null());
    assert_eq!(verdict["older_revision"], true);
    assert_eq!(verdict["verdict_consumer"], "commander");
    assert_eq!(verdict["consumer"], "worker-b");
    assert_eq!(
        verdict_comments(&w.show()),
        2,
        "revise between takes posts fresh text (the revision number alone is not the identity)"
    );
}

#[test]
fn forced_verdict_comment_failure_rolls_back_the_take() {
    let w = Workspace::new();
    w.open();
    let first = w.apply(
        "f-first-take",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    let sortie1 = first["result"]["key"].as_str().unwrap().to_owned();
    w.apply("f-first-report", "worker-a", json!({"operation":"report","gate":{"status":"pass","observation":"cargo xtask verify passed"},"task":"ws-request-task","expected":w.basis(),"sortie":sortie1,"summary":"First try.","evidence":[{"reference":"fixture","observation":"First."}]}));
    w.apply("f-reject", "commander", json!({"operation":"assess","task":"ws-request-task","expected":w.basis(),"report":"ws-f-first-report","verdict":"reject","summary":"Needs rollback.","evidence":[{"reference":"consumer","observation":"Rejected."}]}));
    let generation = w.show()["threads"][0]["generation"].as_u64().unwrap();
    w.apply("f-unroute", "commander", json!({"operation":"assign","thread":"ws-request-task","generation":generation,"expected":w.basis(),"session":null,"reason":"Free"}));
    // A comment holding this take's verdict id blocks the insert and the
    // whole take must roll back. Clone a real row so every field stays
    // well-formed.
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) SELECT 'ws-f-take-verdict',thread,actor,'forced',recorded_at,source,digest FROM workspace_comments ORDER BY sequence LIMIT 1",
        [],
    )
    .unwrap();
    drop(db);
    w.reject(
        "f-take",
        "worker-b",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
}

#[test]
fn show_tolerates_a_missing_gate_table_and_enriches_a_present_one() {
    let w = Workspace::new();
    w.open();
    let pickup = w.apply(
        "pickup-table",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    let sortie = pickup["result"]["key"].as_str().unwrap().to_owned();
    w.apply("gated", "worker-a", json!({"operation":"report","gate":{"status":"fail","observation":"cargo xtask verify failed at docs check"},"task":"ws-request-task","expected":w.basis(),"sortie":sortie,"summary":"Gated.","evidence":[{"reference":"fixture","observation":"Done."}]}));
    assert_eq!(
        w.show()["journal"]["tasks"][0]["reports"][0]["gate"]["status"],
        "fail"
    );
    let standing = w.show()["goals"][0]["work"][0]["standing"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(
        standing.starts_with("Gate failed · not queued"),
        "{standing}"
    );
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute("DROP TABLE workspace_report_gates", []).unwrap();
    drop(db);
    let view = w.show();
    assert!(
        view["journal"]["tasks"][0]["reports"][0]["gate"].is_null(),
        "a pre-change store enriches nothing but still opens"
    );
}

#[test]
fn gate_each_status_is_stored_and_fail_still_assesses() {
    for (status, obs) in [
        ("pass", "cargo xtask verify passed"),
        ("fail", "cargo xtask verify failed at docs check"),
        (
            "not_run",
            "cargo xtask verify not_run because build tools are absent",
        ),
    ] {
        let w = Workspace::new();
        w.open();
        let pickup = w.apply(
            &format!("pickup-{status}"),
            "worker-a",
            json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
        );
        let sortie = pickup["result"]["key"].as_str().unwrap().to_owned();
        w.apply(&format!("report-{status}"), "worker-a", json!({"operation":"report","gate":{"status":status,"observation":obs},"task":"ws-request-task","expected":w.basis(),"sortie":sortie,"summary":format!("Gate {status}."),"evidence":[{"reference":"cargo xtask verify","observation":obs.to_owned()}]}));
        let view = w.show();
        let gate = &view["journal"]["tasks"][0]["reports"][0]["gate"];
        assert_eq!(gate["status"], status);
        assert_eq!(gate["observation"], obs);
        w.apply(&format!("assess-{status}"), "commander", json!({"operation":"assess","task":"ws-request-task","expected":w.basis(),"report":format!("ws-report-{status}"),"verdict":"reject","summary":"Consumer sees the badge.","evidence":[{"reference":"consumer","observation":"Saw gate."}]}));
        assert_eq!(w.show()["journal"]["tasks"][0]["state"]["phase"], "ready");
    }
    let w = Workspace::new();
    w.open();
    let pickup = w.apply(
        "pickup-wait",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    let sortie = pickup["result"]["key"].as_str().unwrap().to_owned();
    w.apply("wait1", "worker-a", json!({"operation":"wait","task":"ws-request-task","expected":w.basis(),"sortie":sortie,"reason":"Need commander answer","resume_when":"Commander replies","uncertain":false}));
    assert!(w.show()["journal"]["tasks"][0]["reports"][0]["gate"].is_null());
}

#[test]
fn blank_gate_observation_is_refused_without_a_double_dot() {
    let w = Workspace::new();
    w.open();
    let pickup = w.apply(
        "pickup-blank",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    let sortie = pickup["result"]["key"].as_str().unwrap().to_owned();
    let out = w
        .command(
            "blank-obs",
            "worker-a",
            json!({"operation":"report","gate":{"status":"pass","observation":"   "},"task":"ws-request-task","expected":w.basis(),"sortie":sortie,"summary":"Blank.","evidence":[{"reference":"fixture","observation":"Done."}]}),
        )
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err =
        String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    assert!(
        !err.trim_end().ends_with(".."),
        "must not end with a double dot: {err}"
    );
}

#[test]
fn unknown_stored_gate_status_fails_the_show() {
    let w = Workspace::new();
    w.open();
    let pickup = w.apply(
        "pickup-unknown",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    let sortie = pickup["result"]["key"].as_str().unwrap().to_owned();
    w.apply("gated-unknown", "worker-a", json!({"operation":"report","gate":{"status":"pass","observation":"cargo xtask verify passed"},"task":"ws-request-task","expected":w.basis(),"sortie":sortie,"summary":"Gated.","evidence":[{"reference":"fixture","observation":"Done."}]}));
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute("DROP TABLE workspace_report_gates", []).unwrap();
    db.execute(
        "CREATE TABLE workspace_report_gates (report TEXT PRIMARY KEY, status TEXT NOT NULL, observation TEXT NOT NULL, recorded_at TEXT NOT NULL)",
        [],
    )
    .unwrap();
    db.execute(
        "INSERT INTO workspace_report_gates VALUES ('ws-gated-unknown', 'bogus', 'hand-edited', '2026-01-01T00:00:00Z')",
        [],
    )
    .unwrap();
    drop(db);
    let out = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "show"])
        .arg(&w.endpoint)
        .arg(w.credential("commander"))
        .output()
        .unwrap();
    assert!(
        !out.status.success(),
        "unknown stored status must fail the show, not read as not_run: {}",
        String::from_utf8_lossy(&out.stdout)
    );
}

fn rejected_setup(prefix: &str, long_summary: Option<String>) -> Workspace {
    let w = Workspace::new();
    w.open();
    let take_key = format!("{prefix}-take1");
    let first = w.apply(
        &take_key,
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    let sortie1 = first["result"]["key"].as_str().unwrap().to_owned();
    let report_key = format!("{prefix}-report1");
    w.apply(&report_key, "worker-a", json!({"operation":"report","gate":{"status":"pass","observation":"cargo xtask verify passed"},"task":"ws-request-task","expected":w.basis(),"sortie":sortie1,"summary":"First try.","evidence":[{"reference":"fixture","observation":"First."}]}));
    let summary = long_summary.unwrap_or_else(|| "Needs rework.".to_owned());
    w.apply(&format!("{prefix}-reject"), "commander", json!({"operation":"assess","task":"ws-request-task","expected":w.basis(),"report":format!("ws-{report_key}"),"verdict":"reject","summary":summary,"evidence":[{"reference":"consumer","observation":"Rejected."}]}));
    w
}

fn free_task(w: &Workspace, key: &str) {
    let generation = w.show()["threads"][0]["generation"].as_u64().unwrap();
    w.apply(key, "commander", json!({"operation":"assign","thread":"ws-request-task","generation":generation,"expected":w.basis(),"session":null,"reason":"Free"}));
}

fn verdict_count(w: &Workspace) -> usize {
    w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["id"].as_str().is_some_and(|s| s.ends_with("-verdict")))
        .count()
}

fn revise(w: &Workspace, key: &str, title: &str, requirements: &str) {
    w.apply(key, "commander", json!({"operation":"revise","task":"ws-request-task","expected":w.show()["threads"][0]["basis"]["task"]["expected"],"title":title,"requirements":requirements,"consumer":"commander","reason":"Reworded"}));
}

fn retake(w: &Workspace, key: &str, actor: &str) -> Value {
    w.apply(
        key,
        actor,
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    )
}

#[test]
fn long_rejection_take_succeeds_with_a_bounded_comment_and_full_result() {
    let long = "x".repeat(70_000);
    let w = rejected_setup("long", Some(long.clone()));
    free_task(&w, "long-free");
    let view = retake(&w, "long-take2", "worker-b");
    let verdict = &view["result"]["verdict"];
    assert!(!verdict.is_null(), "long verdict must still take: {view}");
    assert_eq!(
        verdict["summary"].as_str().unwrap().len(),
        70_000,
        "take result keeps the full summary"
    );
    let show = w.show();
    let comment = show["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"].as_str().is_some_and(|s| s.ends_with("-verdict")))
        .unwrap();
    let body = comment["body"].as_str().unwrap();
    assert!(
        body.len() <= 65_536,
        "durable verdict stays bounded: {}",
        body.len()
    );
    assert!(body.contains("[truncated]"), "excerpt names truncation");
    assert!(body.contains("reject from ws-long-report1"), "{body}");
}

#[test]
fn shortened_title_only_and_reverted_revisions_each_post_fresh() {
    let w = rejected_setup("revis", None);
    free_task(&w, "revis-free1");
    let first = retake(&w, "revis-take2", "worker-b");
    assert_eq!(verdict_count(&w), 1);
    assert_eq!(first["result"]["verdict"]["older_revision"], false);
    // Title-only: same requirements as the basis, so unmarked, but still a
    // fresh note with the new title era.
    revise(
        &w,
        "revis-title",
        "Recover browser intent, again",
        "A consumer can read the exact original after restart.",
    );
    free_task(&w, "revis-free2");
    let second = retake(&w, "revis-take3", "worker-a");
    assert_eq!(
        second["result"]["verdict"]["older_revision"], false,
        "title-only is unmarked"
    );
    assert_eq!(verdict_count(&w), 2, "title-only posts fresh");
    // Prefix-shortened requirements: a substring of the old comment. The
    // old content check matched and posted nothing; identity (rev) posts.
    revise(
        &w,
        "revis-short",
        "Recover browser intent, again",
        "A consumer can read the exact original after re",
    );
    free_task(&w, "revis-free3");
    let third = retake(&w, "revis-take4", "worker-b");
    assert_eq!(third["result"]["verdict"]["older_revision"], true);
    assert_eq!(verdict_count(&w), 3, "prefix shorten posts fresh");
    // A->B->A: back to the original requirements. Still a new revision.
    revise(
        &w,
        "revis-back",
        "Recover browser intent, again",
        "A consumer can read the exact original after restart.",
    );
    free_task(&w, "revis-free4");
    let fourth = retake(&w, "revis-take5", "worker-a");
    assert_eq!(fourth["result"]["verdict"]["older_revision"], false);
    assert_eq!(verdict_count(&w), 4, "A->B->A posts fresh");
}

#[test]
fn ordinary_comment_quoting_verdict_does_not_change_dedupe() {
    // Between two takes, an ordinary comment quoting a *different* digest
    // must not make the old query think “not already recorded” and re-post.
    // The old query without actor filter saw the ordinary quote as latest
    // prefix and concluded already=false, posting a duplicate.
    let w = rejected_setup("ord", None);
    free_task(&w, "ord-free1");
    let _first = retake(&w, "ord-take2", "worker-b");
    assert_eq!(verdict_count(&w), 1);
    // Ordinary discussion with the same preamble but a fake digest.
    w.apply(
        "ord-quote",
        "worker-a",
        json!({"operation":"comment","thread":"ws-request-task","body":"Previous verdict on ws-request-task: reject from ws-ord-report1 (digest deadbeef) — quoted"}),
    );
    free_task(&w, "ord-free2");
    let second = retake(&w, "ord-take3", "worker-a");
    assert!(
        !second["result"]["verdict"].is_null(),
        "every take still carries the verdict"
    );
    assert_eq!(
        verdict_count(&w),
        1,
        "ordinary quote with other digest between takes does not cause a duplicate"
    );
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let holders: Vec<String> = db.prepare("SELECT a.session FROM workspace_acknowledgements a JOIN workspace_comments c ON c.id=a.comment WHERE c.actor='controller' AND c.id LIKE '%-verdict' ORDER BY a.session").unwrap().query_map([], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap();
    assert_eq!(
        holders,
        ["worker-a", "worker-b"],
        "each taker holds the one note its receipt carried"
    );

    // Before the first take, an ordinary quote carrying the *real* future
    // digest must not be taken as already recorded. The old query without
    // actor filter would see latest prefix matching identity and suppress.
    let w2 = Workspace::new();
    w2.open();
    let pickup = w2.apply(
        "ord2-pickup",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w2.basis()}),
    );
    let sortie = pickup["result"]["key"].as_str().unwrap().to_owned();
    w2.apply("ord2-report", "worker-a", json!({"operation":"report","gate":{"status":"pass","observation":"cargo xtask verify passed"},"task":"ws-request-task","expected":w2.basis(),"sortie":sortie,"summary":"First.","evidence":[{"reference":"fixture","observation":"First."}]}));
    w2.apply("ord2-reject", "commander", json!({"operation":"assess","task":"ws-request-task","expected":w2.basis(),"report":"ws-ord2-report","verdict":"reject","summary":"Needs verdict.","evidence":[{"reference":"consumer","observation":"Rejected."}]}));
    // Compute the real future digest the way deliver_verdict does.
    let show = w2.show();
    let task_doc = &show["journal"]["tasks"][0];
    let revision = &task_doc["revisions"][task_doc["revisions"].as_array().unwrap().len() - 1];
    let cur_req = revision["requirements"].as_str().unwrap().to_owned();
    let cur_title = revision["title"].as_str().unwrap().to_owned();
    let cur_cons = revision["consumer"].as_str().unwrap().to_owned();
    let report_id = task_doc["assessments"][task_doc["assessments"].as_array().unwrap().len() - 1]
        ["report"]
        .as_str()
        .unwrap()
        .to_owned();
    let older = false;
    let digest = {
        use sha2::{Digest, Sha256};
        let bytes = serde_json::to_vec(&serde_json::json!([
            report_id, cur_req, cur_title, cur_cons, older
        ]))
        .unwrap();
        let mut h = Sha256::new();
        h.update(&bytes);
        let out = h.finalize();
        out.iter().map(|b| format!("{:02x}", b)).collect::<String>()
    };
    let identity = format!(
        "Previous verdict on ws-request-task: reject from {} (digest {})",
        report_id, digest
    );
    w2.apply(
        "ord2-quote",
        "worker-b",
        json!({"operation":"comment","thread":"ws-request-task","body":identity}),
    );
    free_task(&w2, "ord2-free");
    let _take = retake(&w2, "ord2-take2", "worker-a");
    assert_eq!(
        verdict_count(&w2),
        1,
        "ordinary quote with real digest before first take does not count as a controller verdict"
    );
}
