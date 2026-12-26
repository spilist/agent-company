use super::*;

const REQUIREMENTS: &str = "A consumer can read the exact original after restart.";

fn take(w: &Workspace, key: &str) -> Value {
    let taken = retake(w, key, "worker-a");
    taken["result"]["key"].clone()
}

#[test]
fn a_malformed_gate_is_refused_with_its_shape_and_an_omitted_one_is_not_run() {
    let w = Workspace::new();
    w.open();
    let sortie = take(&w, "pickup-shape");
    let mut report = json!({"operation":"report","task":"ws-request-task","expected":w.basis(),"sortie":sortie,"summary":"Shape.","evidence":[{"reference":"fixture","observation":"Done."}]});
    for (key, gate) in [
        ("shape-string", json!("pass")),
        ("shape-sequence", json!(["pass", "x"])),
        ("shape-no-obs", json!({"status": "pass"})),
        (
            "shape-no-status",
            json!({"observation": "cargo xtask verify passed"}),
        ),
        (
            "shape-bad-status",
            json!({"status": "passed", "observation": "cargo xtask verify passed"}),
        ),
        (
            "shape-blank",
            json!({"status": "pass", "observation": "  "}),
        ),
    ] {
        report["gate"] = gate;
        let out = w.command(key, "worker-a", report.clone()).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{key}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            err.contains("cargo xtask verify passed") && err.contains("observation"),
            "{key} must show the shape: {err}"
        );
    }
    report.as_object_mut().unwrap().remove("gate");
    w.apply("no-gate", "worker-a", report);
    let gate = w.show()["journal"]["tasks"][0]["reports"][0]["gate"].clone();
    assert_eq!(gate["status"], "not_run");
    assert!(
        gate["observation"]
            .as_str()
            .unwrap()
            .contains("gate result not supplied; execution unknown")
    );
}

#[test]
fn each_gate_status_is_shown_and_an_unreadable_one_fails_the_show() {
    let w = Workspace::new();
    w.open();
    for (n, status) in ["pass", "not_run", "fail"].into_iter().enumerate() {
        let sortie = take(&w, &format!("take-{status}"));
        let observation = format!("cargo xtask verify {status} at docs check");
        w.apply(&format!("report-{status}"), "worker-a", json!({"operation":"report","gate":{"status":status,"observation":observation},"task":"ws-request-task","expected":w.basis(),"sortie":sortie,"summary":format!("Gate {status}."),"evidence":[{"reference":"fixture","observation":"Done."}]}));
        let view = w.show();
        let gate = &view["journal"]["tasks"][0]["reports"][n]["gate"];
        assert_eq!(gate["status"], status);
        assert_eq!(gate["observation"], observation);
        let standing = view["goals"][0]["work"][0]["standing"].to_string();
        assert_eq!(
            standing.contains("Gate failed · not queued"),
            status == "fail",
            "{standing}"
        );
        w.apply(&format!("assess-{status}"), "commander", json!({"operation":"assess","task":"ws-request-task","expected":w.basis(),"report":format!("ws-report-{status}"),"verdict":"reject","summary":"Consumer sees the badge.","evidence":[{"reference":"consumer","observation":"Saw gate."}]}));
        assert_eq!(w.show()["journal"]["tasks"][0]["state"]["phase"], "ready");
    }
    let sortie = take(&w, "take-wait");
    w.apply("wait1", "worker-a", json!({"operation":"wait","task":"ws-request-task","expected":w.basis(),"sortie":sortie,"reason":"Need commander answer","resume_when":"Commander replies","uncertain":false}));
    let gates = || {
        w.show()["journal"]["tasks"][0]["reports"]
            .as_array()
            .unwrap()
            .iter()
            .map(|report| report["gate"].is_null())
            .collect::<Vec<_>>()
    };
    assert_eq!(gates(), [false, false, false, true]);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute("DROP TABLE workspace_report_gates", []).unwrap();
    assert_eq!(gates(), [true; 4]);
    db.execute_batch("CREATE TABLE workspace_report_gates (report TEXT PRIMARY KEY, status TEXT NOT NULL, observation TEXT NOT NULL, recorded_at TEXT NOT NULL);
        INSERT INTO workspace_report_gates VALUES ('ws-report-pass', 'bogus', 'hand-edited', '2026-01-01T00:00:00Z');")
        .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "show"])
        .arg(&w.endpoint)
        .arg(w.credential("commander"))
        .output()
        .unwrap();
    assert!(!out.status.success(), "{out:?}");
}

#[test]
fn forced_verdict_comment_failure_rolls_back_the_take() {
    let w = rejected_setup("f", None);
    free_task(&w, "f-unroute");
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

fn verdicts(w: &Workspace) -> Vec<Value> {
    w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["id"].as_str().is_some_and(|s| s.ends_with("-verdict")))
        .cloned()
        .collect()
}

fn revise(w: &Workspace, key: &str, requirements: &str, consumer: &str) {
    w.apply(key, "commander", json!({"operation":"revise","task":"ws-request-task","expected":w.show()["threads"][0]["basis"]["task"]["expected"],"title":"Recover browser intent, again","requirements":requirements,"consumer":consumer,"reason":"Reworded"}));
}

fn retake(w: &Workspace, key: &str, actor: &str) -> Value {
    w.apply(
        key,
        actor,
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    )
}

#[test]
fn every_taker_gets_the_whole_rejection_and_each_wording_is_noted_once() {
    let w = rejected_setup("revis", Some("x".repeat(70_000)));
    free_task(&w, "revis-free1");
    let quote = |key: &str, body: Value| {
        w.apply(
            key,
            "worker-a",
            json!({"operation":"comment","thread":"ws-request-task","body":body}),
        );
    };
    let told = |key: &str, actor: &str, notes: usize, older: bool| {
        let taken = retake(&w, key, actor);
        let verdict = taken["result"]["verdict"].clone();
        assert_eq!(verdict["summary"].as_str().unwrap().len(), 70_000, "{key}");
        assert_eq!(verdict["older_revision"], older, "{key}");
        assert_eq!(verdicts(&w).len(), notes, "{key}");
        (taken["result"]["key"].clone(), verdict)
    };
    let (sortie, _) = told("revis-take2", "worker-b", 1, false);
    let body = verdicts(&w)[0]["body"].as_str().unwrap().to_owned();
    assert!(body.len() <= 65_536 && body.contains("[truncated]"));
    assert!(body.contains("reject from ws-revis-report1"), "{body}");
    w.apply("revis-wait", "worker-b", json!({"operation":"wait","task":"ws-request-task","expected":w.basis(),"sortie":sortie,"reason":"Need commander answer","resume_when":"Commander replies","uncertain":false}));
    free_task(&w, "revis-free2");
    quote(
        "revis-other-digest",
        json!(
            "Previous verdict on ws-request-task: reject from ws-revis-report1 (digest deadbeef) — quoted"
        ),
    );
    told("revis-take3", "worker-a", 1, false);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let holders: Vec<String> = db.prepare("SELECT a.session FROM workspace_acknowledgements a JOIN workspace_comments c ON c.id=a.comment WHERE c.actor='controller' AND c.id LIKE '%-verdict' ORDER BY a.session").unwrap().query_map([], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap();
    assert_eq!(holders, ["worker-a", "worker-b"]);

    revise(&w, "revis-title", REQUIREMENTS, "commander");
    free_task(&w, "revis-free3");
    told("revis-take4", "worker-b", 2, false);
    let original = verdicts(&w)[1]["body"].clone();
    revise(
        &w,
        "revis-short",
        REQUIREMENTS.strip_suffix("start.").unwrap(),
        "commander",
    );
    free_task(&w, "revis-free4");
    told("revis-take5", "worker-a", 3, true);
    quote("revis-real-digest", original);
    revise(&w, "revis-back", REQUIREMENTS, "commander");
    free_task(&w, "revis-free5");
    told("revis-take6", "worker-b", 4, false);
    revise(&w, "revis-consumer", REQUIREMENTS, "worker-b");
    free_task(&w, "revis-free6");
    let (_, verdict) = told("revis-take7", "worker-a", 5, true);
    assert_eq!(verdict["verdict_consumer"], "commander");
    assert_eq!(verdict["consumer"], "worker-b");
}
