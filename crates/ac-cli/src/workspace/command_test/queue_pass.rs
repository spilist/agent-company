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
fn a_refused_report_leaves_the_take_open_until_a_corrected_one_is_recorded_once() {
    let mut c = open(true, false);
    let outside = ("ac:outside-queue", DECLARED);
    for (rows, problem) in [
        (vec![], "neither ac:queue nor ac:outside-queue"),
        (
            vec![("ac:queue", "routine"), ("ac:queue", "decision")],
            "more than one ac:queue row",
        ),
        (
            vec![("ac:queue", "routine ")],
            "not exactly decision or routine",
        ),
        (
            vec![("ac:queue", "routine"), outside],
            "both ac:queue and ac:outside-queue",
        ),
        (vec![outside, outside], "more than one ac:outside-queue row"),
    ] {
        let err = c.refused(&c.submit(c.with(&rows)));
        assert!(err.contains("Report not sent"), "{rows:?}: {err}");
        assert!(err.contains(problem), "{rows:?}: {err}");
        assert!(err.contains("resend with the same key"), "{err}");
    }
    let mut stale = c.report(&[]);
    stale["expected"]["revision"] = json!(22);
    let mut short = c.report(&[]);
    short["commit"] = json!("1234567");
    let mut blank = c.report(&[]);
    blank["gate"]["observation"] = json!("  ");
    for (actor, req) in [
        ("worker-a", stale),
        ("worker-b", c.report(&[])),
        ("worker-a", short),
        ("worker-a", blank),
        ("worker-a", c.with(&[("ac:outside-queue", "  ")])),
    ] {
        let err = c.refused(&c.submit_as(actor, req));
        assert!(!err.contains("Report not sent"), "{err}");
    }
    let view = c.w.show();
    let mut comments = view["comments"].as_array().unwrap().iter();
    assert!(comments.all(|item| item["id"] != "report"));

    let first = success(c.submit(c.report(&["decision"])));
    assert_eq!(
        first["result"]["handoff"],
        json!({"status":"handoff_recorded","mode":"decision"})
    );
    let note = c.note();
    assert!(note.contains("Automatic queue handoff recorded (decision)"));
    assert!(!note.contains("Main must read the external review"));
    assert!(!c.submit(c.report(&["routine"])).status.success());
    queue(&mut c.w, false);
    assert_eq!(first, success(c.submit(c.report(&["decision"]))));
    c.delivered(&["decision"]);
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
            let both = c.with(&[("ac:queue", "routine"), ("ac:outside-queue", DECLARED)]);
            let err = c.refused(&c.submit(both));
            assert!(err.contains("both ac:queue and ac:outside-queue"), "{err}");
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
            c.delivered(if row { &["routine"] } else { &[] });
        }
    }
}

#[test]
fn a_report_the_queue_will_not_take_names_why_and_what_main_does_next() {
    let retry = Some("one automatic retry");
    let returned = Some("Main must return the task so the worker can verify");
    let commit = Some("main must return the task so the worker can commit");
    let queued = ("ac:queue", "routine");
    let outside = ("ac:outside-queue", DECLARED);
    for (gate, rows, status, reason, next) in [
        ("fail", vec![queued], "not_queued", "gate failed", retry),
        ("fail", vec![], "not_queued", "gate failed", returned),
        (
            "fail",
            vec![("ac:queue", "routine ")],
            "not_queued",
            "gate failed and invalid ac:queue mode",
            retry,
        ),
        (
            "fail",
            vec![queued, queued],
            "not_queued",
            "gate failed and duplicate ac:queue rows",
            returned,
        ),
        (
            "not_run",
            vec![queued],
            "not_queued",
            "gate not run",
            returned,
        ),
        ("not_run", vec![], "not_queued", "gate not run", returned),
        (
            "omitted",
            vec![queued],
            "not_queued",
            "gate not supplied",
            returned,
        ),
        (
            "omitted",
            vec![],
            "not_queued",
            "gate not supplied",
            returned,
        ),
        ("no-commit", vec![queued], "not_queued", "no commit", commit),
        (
            "no-commit",
            vec![],
            "not_applicable",
            "the report has no repository commit",
            None,
        ),
        ("no-commit", vec![outside], "outside_queue", DECLARED, None),
        ("pass", vec![outside], "outside_queue", DECLARED, None),
        (
            "fail",
            vec![outside],
            "outside_queue",
            DECLARED,
            Some("no automatic retry or publication"),
        ),
    ] {
        let c = open(true, false);
        let mut r = c.with(&rows);
        match gate {
            "omitted" => {
                r.as_object_mut().unwrap().remove("gate");
            }
            "no-commit" => {
                r.as_object_mut().unwrap().remove("commit");
                r["gate"]["status"] = json!("not_run");
            }
            _ => r["gate"]["status"] = json!(gate),
        }
        let h = handoff(c.submit(r.clone()));
        let case = format!("{gate} {rows:?}: {h}");
        assert_eq!(h["status"], status, "{case}");
        assert!(h["reason"].as_str().unwrap().starts_with(reason), "{case}");
        let note = c.note();
        assert!(note.contains(reason), "{case} {note}");
        assert!(!note.contains("Main must read the external review"));
        match next {
            Some(next) => {
                let told = h["next"].as_str().unwrap();
                assert!(told.contains(next), "{case}");
                assert!(note.contains(told), "{case} {note}");
            }
            None => assert!(h.get("next").is_none(), "{case}"),
        }
        assert_eq!(
            h["unpassed"].is_string(),
            gate == "fail" && status == "outside_queue",
            "{case}"
        );
        assert_eq!(
            note.contains("neither ac:queue nor ac:outside-queue"),
            rows.is_empty() && status == "not_queued",
            "{note}"
        );
        assert_eq!(handoff(c.submit(r)), h);
    }
    let c = open(false, false);
    let mut r = c.with(&[outside]);
    r["gate"]["status"] = json!("fail");
    let h = handoff(c.submit(r));
    assert_eq!(h["status"], "not_applicable");
    assert!(!h["reason"].as_str().unwrap().contains("row"));
}
