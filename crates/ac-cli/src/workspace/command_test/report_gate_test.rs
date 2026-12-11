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
        ("shape-no-obs", json!({"status": "pass"})),
        (
            "shape-no-status",
            json!({"observation": "make verify passed"}),
        ),
        ("shape-empty", json!({})),
        (
            "shape-bad-status",
            json!({"status": "passed", "observation": "make verify passed"}),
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
            err.contains("make verify passed"),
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
    w.apply("d-first-report", "worker-a", json!({"operation":"report","gate":{"status":"pass","observation":"make verify passed"},"task":"ws-request-task","expected":w.basis(),"sortie":sortie1,"summary":"First try.","evidence":[{"reference":"fixture","observation":"First."}]}));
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
    w.apply("f-first-report", "worker-a", json!({"operation":"report","gate":{"status":"pass","observation":"make verify passed"},"task":"ws-request-task","expected":w.basis(),"sortie":sortie1,"summary":"First try.","evidence":[{"reference":"fixture","observation":"First."}]}));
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
    w.apply("gated", "worker-a", json!({"operation":"report","gate":{"status":"fail","observation":"make verify failed at docs check"},"task":"ws-request-task","expected":w.basis(),"sortie":sortie,"summary":"Gated.","evidence":[{"reference":"fixture","observation":"Done."}]}));
    assert_eq!(
        w.show()["journal"]["tasks"][0]["reports"][0]["gate"]["status"],
        "fail"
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
        ("pass", "make verify passed"),
        ("fail", "make verify failed at docs check"),
        (
            "not_run",
            "make verify not_run because build tools are absent",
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
        w.apply(&format!("report-{status}"), "worker-a", json!({"operation":"report","gate":{"status":status,"observation":obs},"task":"ws-request-task","expected":w.basis(),"sortie":sortie,"summary":format!("Gate {status}."),"evidence":[{"reference":"make verify","observation":obs.to_owned()}]}));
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
