use super::*;
use std::{fs, process::Output};

const TASK: &str = "ws-request-task";
const DECLARED: &str = "private fixture, no publication";
struct Case {
    w: Workspace,
    report: Value,
}
fn queue(w: &mut Workspace, on: bool) {
    w.stop();
    let path = w.directory.path().join("builtin-landing");
    if on {
        fs::write(path, "").unwrap();
    } else {
        let _ = fs::remove_file(path);
    }
    w.start();
}
fn open(automatic: bool, foreign: bool) -> Case {
    let mut w = Workspace::new();
    if automatic {
        queue(&mut w, true);
    }
    if foreign {
        w.apply("foreign-repo","commander",json!({"operation":"repository","slug":"foreign","remote":"https://example.test/unit.git","reason":"Different repository"}));
        w.apply("request","commander",json!({"operation":"open","title":"Other","body":"Other","requirements":"Other","session":"worker-a","consumer":"commander","repository":"foreign"}));
        let source = w.show()["comments"][0]["source"].clone();
        w.apply("grant-a","commander",json!({"operation":"grant","session":"worker-a","scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Fixture"}));
    } else {
        w.open();
    }
    let take = w.apply(
        "take",
        "worker-a",
        json!({"operation":"take","task":TASK,"expected":w.basis()}),
    );
    let report = json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":take["result"]["key"],"summary":"Deliver fixture","commit":"1".repeat(40),"gate":{"status":"pass","observation":"Verification passed"},"evidence":[{"reference":"test","observation":"Independent result"}]});
    Case { w, report }
}
impl Case {
    fn with(&self, rows: &[(&str, &str)]) -> Value {
        let mut r = self.report.clone();
        for (reference, observation) in rows {
            r["evidence"]
                .as_array_mut()
                .unwrap()
                .push(json!({"reference":reference,"observation":observation}));
        }
        r
    }
    fn report(&self, modes: &[&str]) -> Value {
        self.with(&modes.iter().map(|m| ("ac:queue", *m)).collect::<Vec<_>>())
    }
    fn outside(&self) -> Value {
        self.with(&[("ac:outside-queue", DECLARED)])
    }
    fn submit_as(&self, actor: &str, req: Value) -> Output {
        self.w.command("report", actor, req).output().unwrap()
    }
    fn submit(&self, req: Value) -> Output {
        self.submit_as("worker-a", req)
    }
    fn count(&self) -> i64 {
        rusqlite::Connection::open(self.w.store.join("journal.sqlite3"))
            .unwrap()
            .query_row(
                "SELECT count(*) FROM workspace_requests WHERE key='report'",
                [],
                |r| r.get(0),
            )
            .unwrap()
    }
    fn note(&self) -> String {
        self.w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == "report")
            .unwrap()["body"]
            .as_str()
            .unwrap()
            .to_owned()
    }
    fn refused(&self, out: &Output) -> String {
        assert!(!out.status.success(), "accepted");
        assert_eq!(self.count(), 0);
        let view = self.w.show();
        assert_eq!(view["journal"]["tasks"][0]["state"]["phase"], "running");
        String::from_utf8_lossy(&out.stderr).into_owned()
    }
    fn delivered(&self, modes: &[&str]) {
        let v = self.w.show();
        let t = &v["journal"]["tasks"][0];
        assert_eq!(t["state"]["phase"], "reported");
        let reports = t["reports"].as_array().unwrap();
        assert_eq!(reports.len(), 1);
        let rows = reports[0]["evidence"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["reference"] == "ac:queue")
            .map(|e| e["observation"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(rows, modes);
        assert_eq!(self.count(), 1);
    }
}
fn handoff(out: Output) -> Value {
    success(out)["result"]["handoff"].clone()
}
#[test]
fn omission_leaves_take_open_then_corrected_report_replays() {
    let c = open(true, false);
    let err = c.refused(&c.submit(c.report(&[])));
    for word in [
        "Report not sent",
        "ac:outside-queue",
        "ac:queue",
        "decision",
        "routine",
        "Never add ac:queue or publish",
    ] {
        assert!(err.contains(word), "{word}: {err}");
    }
    assert!(
        !c.w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["id"] == "report")
    );
    let fixed = c.report(&["decision"]);
    let first = success(c.submit(fixed.clone()));
    assert_eq!(first["result"]["handoff"]["status"], "handoff_recorded");
    assert_eq!(first["result"]["handoff"]["mode"], "decision");
    assert_eq!(first, success(c.submit(fixed)));
    assert!(!c.submit(c.report(&["routine"])).status.success());
    assert!(
        c.note()
            .contains("Automatic queue handoff recorded (decision)")
    );
    assert!(!c.note().contains("Main must read the external review"));
    c.delivered(&["decision"]);
}
#[test]
fn duplicated_unknown_or_conflicting_rows_are_refused() {
    let outside = ("ac:outside-queue", DECLARED);
    for rows in [
        vec![("ac:queue", "routine"), ("ac:queue", "routine")],
        vec![("ac:queue", "routine"), ("ac:queue", "decision")],
        vec![("ac:queue", "decsion")],
        vec![("ac:queue", "routine ")],
        vec![("ac:queue", "routine"), outside],
        vec![outside, outside],
    ] {
        let c = open(true, false);
        let err = c.refused(&c.submit(c.with(&rows)));
        assert!(err.contains("Report not sent"), "{rows:?}: {err}");
    }
    let c = open(true, false);
    c.refused(&c.submit(c.with(&[("ac:outside-queue", "  ")])));
}
#[test]
fn both_rows_are_refused_in_every_queue_state() {
    for (automatic, foreign) in [(false, false), (true, true)] {
        let c = open(automatic, foreign);
        let both = c.with(&[("ac:queue", "routine"), ("ac:outside-queue", DECLARED)]);
        let err = c.refused(&c.submit(both));
        assert!(err.contains("both ac:queue and ac:outside-queue"), "{err}");
    }
}
#[test]
fn declared_outside_delivery_is_recorded_and_named_to_main() {
    let c = open(true, false);
    let first = success(c.submit(c.outside()));
    assert_eq!(first["result"]["handoff"]["status"], "outside_queue");
    assert_eq!(first["result"]["handoff"]["reason"], DECLARED);
    assert_eq!(first, success(c.submit(c.outside())));
    assert!(
        c.note()
            .contains(&format!("Outside automatic queue (declared: {DECLARED})"))
    );
    assert!(!c.note().contains("Main must read the external review"));
    c.delivered(&[]);
}
#[test]
fn nonqueue_submissions_remain_ordinary_reports() {
    for (automatic, foreign, reason, row_note) in [
        (
            false,
            false,
            "the automatic queue is not enabled",
            "the ac:queue row stays on the report and can enter the queue once it is enabled",
        ),
        (
            true,
            true,
            "the automatic queue serves only the ac repository",
            "the ac:queue row is ignored",
        ),
    ] {
        for row in [false, true] {
            let c = open(automatic, foreign);
            let h = handoff(c.submit(c.report(if row { &["routine"] } else { &[] })));
            let reason = if row {
                format!("{reason}; {row_note}")
            } else {
                reason.to_owned()
            };
            assert_eq!(h, json!({"status":"not_applicable","reason":reason}));
            let note = c.note();
            assert!(note.contains(&format!("Automatic queue not applicable ({reason})")));
            assert!(note.contains("Main must read the external review"));
            assert!(!note.contains("Outside automatic queue"));
            c.delivered(if row { &["routine"] } else { &[] });
        }
    }
}
#[test]
fn unpassed_reports_are_accepted_and_a_queue_row_is_named_not_queued() {
    for (status, reason) in [
        ("not_run", "gate not run"),
        ("omitted", "gate not supplied"),
        ("no-commit", "no commit"),
        ("fail", "gate failed"),
    ] {
        for row in [true, false] {
            if status == "no-commit" && !row {
                continue;
            }
            let c = open(true, false);
            let mut r = c.report(if row { &["routine"] } else { &[] });
            match status {
                "omitted" => {
                    r.as_object_mut().unwrap().remove("gate");
                }
                "no-commit" => {
                    r.as_object_mut().unwrap().remove("commit");
                }
                _ => r["gate"]["status"] = json!(status),
            }
            let h = handoff(c.submit(r.clone()));
            assert_eq!(h["status"], "not_queued", "{status}: {h}");
            assert_eq!(h["reason"], reason);
            let next = h["next"].as_str().expect("missing handoff next step");
            let note = c.note();
            assert!(note.contains(next) && note.contains(reason), "{note}");
            assert!(!note.contains("Main must read the external review"));
            if row && status == "fail" {
                assert!(next.contains("one automatic retry") && next.contains("if no retry"));
            } else {
                assert!(next.contains("No automatic retry"));
                assert!(next.to_lowercase().contains("main must return"));
                assert!(next.contains("verify") && next.contains("resubmit"));
            }
            if row {
                assert!(note.contains("ac:queue present"));
            } else {
                assert_eq!(h["row"], "none");
                assert!(note.contains("neither ac:queue nor ac:outside-queue"));
            }
            assert_eq!(handoff(c.submit(r)), h);
        }
    }
}
#[test]
fn invalid_mode_needs_correction_even_when_a_failed_gate_can_retry() {
    let c = open(true, false);
    let mut r = c.report(&["routine "]);
    r["gate"]["status"] = json!("fail");
    let h = handoff(c.submit(r));
    assert_eq!(h["reason"], "gate failed and invalid ac:queue mode");
    assert!(h["next"].as_str().unwrap().contains("one automatic retry"));
    assert!(c.note().contains("invalid ac:queue mode"));
}
#[test]
fn duplicate_queue_rows_explain_why_a_failed_gate_will_not_retry() {
    for rows in [["routine", "routine"], ["routine", "decision"]] {
        let c = open(true, false);
        let mut r = c.report(&rows);
        r["gate"]["status"] = json!("fail");
        let h = handoff(c.submit(r.clone()));
        assert_eq!(h["status"], "not_queued");
        assert_eq!(h["reason"], "gate failed and duplicate ac:queue rows");
        let next = h["next"].as_str().unwrap();
        assert!(next.contains("No automatic retry"));
        assert!(next.contains("exactly one"));
        let note = c.note();
        assert!(note.contains(h["reason"].as_str().unwrap()));
        assert!(note.contains(next));
        assert_eq!(handoff(c.submit(r)), h);
        c.delivered(&rows);
    }
}
#[test]
fn workspace_delivery_without_a_commit_asks_for_no_verification() {
    for declared in [false, true] {
        let c = open(true, false);
        let mut r = if declared { c.outside() } else { c.report(&[]) };
        r.as_object_mut().unwrap().remove("commit");
        r["gate"] = json!({"status":"not_run","observation":"workspace delivery"});
        let h = handoff(c.submit(r));
        let gate = &c.w.show()["journal"]["tasks"][0]["reports"][0]["gate"];
        assert_eq!(gate["observation"], "workspace delivery");
        if declared {
            assert_eq!(h, json!({"status":"outside_queue","reason":DECLARED}));
        } else {
            assert_eq!(h["status"], "not_applicable", "{h}");
            assert!(
                h["reason"]
                    .as_str()
                    .unwrap()
                    .contains("no repository commit")
            );
            assert!(h.get("next").is_none());
        }
        let note = c.note();
        assert!(!note.contains("Main must return the task"), "{note}");
        assert!(!note.contains("verify the commit"), "{note}");
        assert!(!note.contains("Main must read the external review"));
    }
}
#[test]
fn each_queue_row_mistake_is_refused_with_its_own_reason() {
    for (rows, problem) in [
        (&[][..], "neither ac:queue nor ac:outside-queue"),
        (
            &["routine, verified"][..],
            "not exactly decision or routine",
        ),
        (&["routine", "routine"][..], "more than one ac:queue row"),
    ] {
        let c = open(true, false);
        let err = c.refused(&c.submit(c.report(rows)));
        assert!(err.contains(problem), "{rows:?}: {err}");
        assert!(err.contains("resend with the same key"), "{err}");
    }
}

#[test]
fn unpassed_report_with_a_declared_hold_keeps_the_declaration_and_names_the_next_step() {
    for (status, reason) in [
        ("fail", "gate failed"),
        ("not_run", "gate not run"),
        ("omitted", "gate not supplied"),
    ] {
        let c = open(true, false);
        let mut r = c.outside();
        match status {
            "omitted" => {
                r.as_object_mut().unwrap().remove("gate");
            }
            _ => r["gate"]["status"] = json!(status),
        }
        let h = handoff(c.submit(r));
        assert_eq!(h["status"], "outside_queue");
        assert_eq!(h["reason"], DECLARED);
        assert_eq!(h["unpassed"], reason);
        assert!(c.note().contains(h["next"].as_str().unwrap()));
        let note = c.note();
        assert!(note.contains(&format!("Outside automatic queue (declared: {DECLARED})")));
        assert!(note.contains(&format!("report not passed ({reason})")));
        assert!(note.contains("no automatic retry or publication"));
        assert!(!note.contains("Main must read the external review"));
    }
    let c = open(false, false);
    let mut r = c.outside();
    r["gate"]["status"] = json!("fail");
    let h = handoff(c.submit(r));
    assert_eq!(h["status"], "not_applicable");
    assert!(!h["reason"].as_str().unwrap().contains("row"));
}
#[test]
fn verify_and_commit_shape_errors_are_not_handoff_requests() {
    for shape in ["blank-observation", "abbreviated-commit"] {
        let c = open(true, false);
        let mut r = c.report(&[]);
        if shape == "blank-observation" {
            r["gate"]["observation"] = json!("  ");
        } else {
            r["commit"] = json!("1234567");
        }
        let err = c.refused(&c.submit(r));
        assert!(!err.contains("ac:outside-queue"), "{shape}: {err}");
    }
}

#[test]
fn old_delivery_can_be_returned_and_resubmitted_without_editing_the_old_report() {
    let c = open(true, false);
    let first = c.w.apply("report", "worker-a", c.outside());
    let previous = c.w.show()["journal"]["tasks"][0]["reports"][0].clone();
    c.w.apply("manual-return","commander",json!({"operation":"assess","task":TASK,"expected":c.w.basis(),"report":"ws-report","verdict":"reject","summary":"Confirm an authorized public handoff and verify again","evidence":[{"reference":"consumer","observation":"Outside the queue"}]}));
    assert!(
        !c.w.command("stale", "worker-a", c.report(&["decision"]))
            .output()
            .unwrap()
            .status
            .success()
    );
    let picked = c.w.apply(
        "retake",
        "worker-a",
        json!({"operation":"take","task":TASK,"expected":c.w.basis()}),
    );
    let mut next = c.report(&["decision"]);
    next["expected"] = c.w.basis();
    next["sortie"] = picked["result"]["key"].clone();
    let second = c.w.apply("corrected", "worker-a", next);
    let reports = c.w.show()["journal"]["tasks"][0]["reports"].clone();
    assert_eq!(reports.as_array().unwrap().len(), 2);
    assert_eq!(reports[0], previous);
    assert_eq!(reports[0]["commit"], reports[1]["commit"]);
    assert_eq!(first["result"]["handoff"]["status"], "outside_queue");
    assert_eq!(second["result"]["handoff"]["status"], "handoff_recorded");
}
#[test]
fn ownership_and_basis_refusals_come_before_the_handoff_check() {
    let c = open(true, false);
    let mut stale = c.report(&[]);
    stale["expected"]["revision"] = json!(22);
    let other = c.submit_as("worker-b", c.report(&[]));
    let mut short = c.report(&[]);
    short["commit"] = json!("1234567");
    for out in [c.submit(stale), other, c.submit(short)] {
        let err = c.refused(&out);
        assert!(!err.contains("Report not sent"), "{err}");
    }
    assert!(c.submit(c.outside()).status.success());
}
#[test]
fn replay_after_a_lost_response_returns_the_stored_receipt() {
    let mut c = open(true, false);
    let first = success(c.submit(c.report(&["routine"])));
    queue(&mut c.w, false);
    assert_eq!(first, success(c.submit(c.report(&["routine"]))));
    c.delivered(&["routine"]);
}
