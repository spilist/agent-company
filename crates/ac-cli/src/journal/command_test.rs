#[path = "../../../ac-agents/src/testing/process.rs"]
pub mod process_support;
#[path = "../testing/requests.rs"]
mod requests;
use process_support::json as success;

use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

struct Fixture {
    directory: tempfile::TempDir,
    store: PathBuf,
    source: Value,
}

impl Fixture {
    fn new() -> Self {
        Self::for_request(
            "  Preserve this request.\nAnd its context.  ",
            "The consumer can recover the original request.",
        )
    }

    fn for_request(original: &str, requirements: &str) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let log = directory.path().join("original.jsonl");
        let lines = [
            json!({"type":"session_meta","payload":{"id":"test-session"}}),
            json!({"type":"response_item","timestamp":"2026-12-05T00:00:00Z","payload":{
                "type":"message","id":"proposal","role":"assistant","content":[{"type":"output_text","text":"Proposed work"}]}}),
            json!({"type":"response_item","timestamp":"2026-12-05T00:00:00Z","payload":{
                "type":"message","id":"original","role":"user","content":[{"type":"input_text","text":original}],
                "internal_chat_message_metadata_passthrough":{"content_item_metadata":[{"provenance":{"type":"user"}}]}}}),
        ];
        fs::write(&log, lines.map(|line| format!("{line}\n")).concat()).unwrap();
        let store = directory.path().join("store");
        let imported = success(
            Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["conversations", "import", "codex"])
                .arg(&store)
                .arg(&log)
                .output()
                .unwrap(),
        );
        let source =
            json!({"session":"test-session","event":"original","snapshot":imported[0]["snapshot"]});
        let f = Self {
            directory,
            store,
            source,
        };
        f.ok("mission", "officer", json!({"operation":"mission","title":"Preserve outcomes","intent":"Trace one delivered improvement.","source":f.source}));
        f.ok("task", "officer", json!({"operation":"task","mission":"mission","mission_revision":1,
            "title":"Improve ac","requirements":requirements,"consumer":"reviewer",
            "authority":"Commander delegated technical verification to reviewer.","reference":"https://example.test/issue/1"}));
        f
    }

    fn request(&self, key: &str, actor: &str, command: Value) -> PathBuf {
        requests::write(self.directory.path(), key, actor, command)
    }

    fn process(&self, path: &Path) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ac"));
        cmd.args(["journal", "apply"]).arg(&self.store).arg(path);
        cmd
    }

    fn run(&self, key: &str, actor: &str, command: Value) -> Output {
        self.process(&self.request(key, actor, command))
            .output()
            .unwrap()
    }

    fn ok(&self, key: &str, actor: &str, command: Value) -> Value {
        success(self.run(key, actor, command))
    }

    fn reject(&self, key: &str, actor: &str, command: Value) -> String {
        let before = self.show();
        let output = self.run(key, actor, command);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
        assert!(!output.stderr.is_empty());
        let after = self.show();
        for field in ["missions", "tasks", "entries"] {
            assert_eq!(before[field], after[field]);
        }
        String::from_utf8(output.stderr).unwrap()
    }

    fn show(&self) -> Value {
        success(
            Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["journal", "show"])
                .arg(&self.store)
                .output()
                .unwrap(),
        )
    }

    fn expected(&self) -> Value {
        let snapshot = self.show();
        let state = &snapshot["tasks"][0]["state"];
        json!({"mission_revision":snapshot["missions"][0]["revisions"].as_array().unwrap().last().unwrap()["revision"],
            "revision":state["revision"],"generation":state["generation"]})
    }

    fn change(&self, operation: &str) -> Value {
        json!({"operation":operation,"task":"task","expected":self.expected()})
    }

    fn report(&self, sortie: &str) -> Value {
        let mut command = self.change("report");
        command["sortie"] = sortie.into();
        command["summary"] = "The original request is recoverable.".into();
        command["evidence"] = evidence();
        command
    }

    fn assess(&self, report: &str) -> Value {
        let mut command = self.change("assess");
        command["report"] = report.into();
        command["verdict"] = "accept".into();
        command["summary"] = "Recovered the request as the consuming reader.".into();
        command["evidence"] = evidence();
        command["evidence"][0]["observation"] = "Counterexample: The reader sees a paraphrase.\nRuled out by comparing the exact text and source identity.".into();
        command
    }

    fn revise(&self) -> Value {
        let mut command = self.change("revise");
        for (field, value) in [
            ("title", "Improve ac again"),
            ("requirements", "Recover after restart too."),
            ("consumer", "reviewer"),
            ("authority", "Delegated consumer verification."),
            ("reason", "Consumer needs restart recovery."),
        ] {
            command[field] = value.into();
        }
        command
    }
}

fn evidence() -> Value {
    json!([{"reference":"file:///tmp/observed.json","observation":"Exact original text and source identity were recovered."}])
}

#[test]
fn acceptance_must_answer_the_current_counterexample() {
    for (original, condition, wrong, distraction, observed) in [
        (
            "Keep the web keyboard and compose locally.",
            "Make typing faster.",
            "The device keyboard replaces the web keyboard.",
            "Slow typing.\nRuled out by timing native input.",
            "tapping the same web keyboard offline and seeing the composed text.",
        ),
        (
            "Rotate across all supported clients, including the newly added one.",
            "Start a client on this host.",
            "A stand-in counts as real pickup for the missing client.",
            "Launch failure.\nRuled out by starting a stub.",
            "observing real pickup on a second host with the missing client installed.",
        ),
        (
            "Run only Rust backend code, including extensions.",
            "Build the Rust executable.",
            "A child observer needs a Python runtime.",
            "Compilation failure.\nRuled out by building the Rust binary.",
            "tracing observer startup and finding only the Rust process tree.",
        ),
        (
            "Use the shared quota display.",
            "Show usage.",
            "A second renderer duplicates the quota bar.",
            "Missing values.\nRuled out by comparing displayed totals.",
            "following both views to the same component after deleting the duplicate.",
        ),
    ] {
        let f = Fixture::for_request(
            original,
            &format!("1. {condition}\n  2. Counterexample: {wrong}\nCheck the delivered behavior."),
        );
        f.ok("claim", "worker", f.change("claim"));
        let mut report = f.report("claim");
        report["summary"] = condition.into();
        report["evidence"] = json!([{"reference":"trial","observation":distraction}]);
        f.ok("candidate", "worker", report.clone());
        let mut assessment = f.assess("candidate");
        assessment["summary"] = "Inspected the candidate.".into();
        for (key, observation) in [
            ("generic", "Checks passed.".to_owned()),
            ("unrelated", format!("Counterexample: {distraction}")),
            (
                "no-proof",
                format!("Counterexample: {wrong}\nRuled out by  \t"),
            ),
        ] {
            assessment["evidence"][0]["observation"] = observation.into();
            let refusal = f.reject(key, "reviewer", assessment.clone());
            assert!(refusal.contains("Counterexample:"), "{refusal}");
        }
        assert_eq!(f.show()["tasks"][0]["state"]["phase"], "reported");
        report["evidence"][0]["observation"] = observed.into();
        f.ok("corrected", "worker", report);
        assessment["report"] = "corrected".into();
        assessment["evidence"][0]["observation"] =
            format!("Counterexample: {wrong}\nRuled out by {observed}").into();
        f.ok("accepted", "reviewer", assessment);
        assert_eq!(f.show()["tasks"][0]["state"]["phase"], "accepted");
    }
}

#[test]
fn a_marked_requirement_must_be_answerable_before_a_worker_can_take_it() {
    let f = Fixture::new();
    let mut create = json!({"operation":"task", "mission":"mission", "mission_revision":1,
        "title":"Preserve bytes", "consumer":"reviewer", "authority":"Delegated verification."});
    create["requirements"] = "1. Counterexample:  \nThe original is lost.".into();
    let refused = f.reject("wrapped", "officer", create);
    assert!(refused.contains("Counterexample:"), "{refused}");
    let mut revision = f.revise();
    revision["requirements"] = "1. A real condition.\n  2. Counterexample: <wrong outcome>".into();
    let refused = f.reject("placeholder", "officer", revision);
    assert!(refused.contains("Counterexample:"), "{refused}");
}

#[test]
fn a_revision_can_require_a_second_disproof() {
    let f = Fixture::for_request(
        "Preserve the text and context across restarts.",
        "1. Counterexample: The reader sees a paraphrase.",
    );
    let mut revision = f.revise();
    revision["requirements"] = "1. Counterexample: The reader sees a paraphrase.\r\n  2. Counterexample: Context disappears on restart.".into();
    f.ok("revised", "officer", revision);
    f.ok("claim", "worker", f.change("claim"));
    f.ok("report", "worker", f.report("claim"));
    let mut assessment = f.assess("report");
    f.reject("partial", "reviewer", assessment.clone());
    assessment["evidence"].as_array_mut().unwrap().push(json!({
        "reference":"restart",
        "observation":"Counterexample: Context disappears on restart.\r\nRuled out by recovering both adjacent messages after restarting."
    }));
    f.ok("complete", "reviewer", assessment);
}

#[test]
fn cli_enforces_real_identity_revision_and_report_boundaries_while_retaining_history() {
    let f = Fixture::new();
    f.ok("sortie", "worker", f.change("claim"));
    assert_eq!(f.expected()["generation"], 1);
    f.reject("wrong-owner", "other", f.report("sortie"));
    f.reject("wrong-sortie", "worker", f.report("missing"));
    let mut empty = f.report("sortie");
    empty["evidence"] = json!([]);
    f.reject("empty-evidence", "worker", empty);
    f.ok("report-1", "worker", f.report("sortie"));
    f.reject("self-approve", "worker", f.assess("report-1"));
    f.ok("report-2", "worker", f.report("sortie"));
    f.reject("old-report", "reviewer", f.assess("report-1"));
    let assessment = f.assess("report-2");
    let receipt = f.ok("accepted", "reviewer", assessment.clone());
    assert_eq!(f.show()["tasks"][0]["state"]["phase"], "accepted");
    let old_report = f.report("sortie");
    f.ok("revised", "officer", f.revise());
    assert_eq!(f.ok("accepted", "reviewer", assessment.clone()), receipt);
    assert_eq!(f.show()["tasks"][0]["state"]["phase"], "ready");
    f.reject("stale-assessment", "reviewer", assessment);
    f.ok("sortie-2", "worker", f.change("claim"));
    f.reject("stale-generation", "worker", old_report);
    let mut waiting = f.change("wait");
    waiting["sortie"] = "sortie-2".into();
    waiting["reason"] = "External write receipt was lost.".into();
    waiting["resume_when"] = "Exact remote identity is reconciled.".into();
    waiting["uncertain"] = true.into();
    f.ok("uncertain", "worker", waiting);
    let held = f.show();
    let task = &held["tasks"][0];
    assert_eq!(task["state"]["phase"], "waiting");
    let report = task["reports"].as_array().unwrap().last().unwrap();
    assert_eq!(report["outcome"], "uncertain");
    assert_eq!(
        report["resume_when"],
        "Exact remote identity is reconciled."
    );
    f.reject("uncertain-accept", "reviewer", f.assess("uncertain"));
    let cancelled_report = f.report("sortie-2");
    let mut cancel = f.change("cancel");
    cancel["reason"] = "Stop this sortie.".into();
    f.ok("cancelled", "officer", cancel);
    let refused = f.run("cancelled-report", "worker", cancelled_report);
    let told = String::from_utf8_lossy(&refused.stderr);
    assert!(told.contains("The task phase must allow report; inspect journal rules."));
    f.ok("reopened", "officer", f.revise());
    f.ok("sortie-3", "worker", f.change("claim"));
    let mission_stale = f.report("sortie-3");
    f.ok("mission-revision", "officer", json!({"operation":"revise_mission","mission":"mission","expected_revision":1,
        "title":"Revised intent","intent":"Preserve old acceptance after changed intent.","source":f.source}));
    f.reject("mission-stale-report", "worker", mission_stale);
    let final_view = f.show();
    let task = &final_view["tasks"][0];
    assert_eq!(
        task["state"],
        json!({"phase":"ready","revision":4,"generation":3})
    );
    assert_eq!(task["assessments"].as_array().unwrap().len(), 1);
    assert_eq!(
        task["assessments"][0]["summary"],
        "Recovered the request as the consuming reader."
    );
    assert_eq!(task["reports"].as_array().unwrap().len(), 3);
    assert_eq!(task["sorties"].as_array().unwrap().len(), 3);
    assert!(task["current_sortie"].is_null());
    assert_eq!(
        final_view["missions"][0]["revisions"][0]["original"]["content"][0]["text"],
        "  Preserve this request.\nAnd its context.  "
    );
    assert_eq!(
        final_view["missions"][0]["revisions"][0]["before"][0]["id"],
        "proposal"
    );
    assert_eq!(
        final_view["missions"][0]["revisions"][0]["before"][0]["content"][0]["text"],
        "Proposed work"
    );
    f.reject(
        "unpreserved",
        "officer",
        json!({"operation":"mission","title":"Missing source","intent":"No fabricated original.",
        "source":{"session":"test-session","event":"absent","snapshot":f.source["snapshot"]}}),
    );
}

#[test]
fn competing_processes_and_lost_receipts_produce_one_committed_claim() {
    let f = Fixture::new();
    let requests: Vec<_> = (0..6)
        .map(|i| {
            f.request(
                &format!("claim-{i}"),
                &format!("worker-{i}"),
                f.change("claim"),
            )
        })
        .collect();
    let mut children: Vec<_> = requests
        .iter()
        .map(|path| {
            f.process(path)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    let outputs: Vec<_> = children
        .drain(..)
        .map(|child| child.wait_with_output().unwrap())
        .collect();
    let winners: Vec<_> = outputs
        .iter()
        .enumerate()
        .filter(|(_, output)| output.status.success())
        .map(|(i, _)| i)
        .collect();
    assert_eq!(winners.len(), 1);
    let winner = winners[0];
    let original: Value = serde_json::from_slice(&outputs[winner].stdout).unwrap();
    assert_eq!(
        success(f.process(&requests[winner]).output().unwrap()),
        original
    );
    let mut changed: Value = serde_json::from_slice(&fs::read(&requests[winner]).unwrap()).unwrap();
    changed["actor"] = "different".into();
    fs::write(&requests[winner], changed.to_string()).unwrap();
    assert_eq!(
        f.process(&requests[winner]).output().unwrap().status.code(),
        Some(2)
    );
    assert_eq!(f.show()["tasks"][0]["sorties"].as_array().unwrap().len(), 1);
    let actor = format!("worker-{winner}");
    let path = f.request("lost-receipt", &actor, f.report(&format!("claim-{winner}")));
    assert!(
        f.process(&path)
            .stdout(Stdio::null())
            .status()
            .unwrap()
            .success()
    );
    let recovered = success(f.process(&path).output().unwrap());
    assert_eq!(recovered["state"]["phase"], "reported");
    assert_eq!(f.show()["tasks"][0]["reports"].as_array().unwrap().len(), 1);
}

#[test]
fn receipt_failure_rolls_back_mutation_and_killed_writer_is_recoverable() {
    let f = Fixture::new();
    let db = rusqlite::Connection::open(f.store.join("journal.sqlite3")).unwrap();
    db.execute_batch("CREATE TRIGGER fail_receipt BEFORE INSERT ON journal BEGIN SELECT RAISE(ABORT, 'receipt fault'); END;").unwrap();
    f.reject("atomic", "worker", f.change("claim"));
    db.execute_batch("DROP TRIGGER fail_receipt; BEGIN IMMEDIATE;")
        .unwrap();
    let path = f.request("interrupted", "worker", f.change("claim"));
    let mut child = f
        .process(&path)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    assert!(child.try_wait().unwrap().is_none());
    child.kill().unwrap();
    child.wait().unwrap();
    db.execute_batch("COMMIT;").unwrap();
    assert_eq!(f.show()["tasks"][0]["state"]["phase"], "ready");
    assert_eq!(
        success(f.process(&path).output().unwrap())["state"]["generation"],
        1
    );
    assert_eq!(f.show()["tasks"][0]["sorties"].as_array().unwrap().len(), 1);
}

#[test]
fn rejected_assessment_releases_owner_and_fences_a_new_sortie_on_the_same_revision() {
    let f = Fixture::new();
    f.ok("first-sortie", "worker", f.change("claim"));
    let stale = f.report("first-sortie");
    f.ok("first-report", "worker", stale.clone());
    let mut assessment = f.assess("first-report");
    assessment["verdict"] = "reject".into();
    assessment["evidence"] = evidence();
    assessment["summary"] = "The reader still needs a usable view.".into();
    f.ok("rejected", "reviewer", assessment);
    assert!(f.show()["tasks"][0]["current_sortie"].is_null());
    f.ok("second-sortie", "worker", f.change("claim"));
    assert_eq!(
        f.expected(),
        json!({"mission_revision":1,"revision":1,"generation":2})
    );
    f.reject("stale-same-revision", "worker", stale);
    f.ok("second-report", "worker", f.report("second-sortie"));
    f.ok("final-assessment", "reviewer", f.assess("second-report"));
    let snapshot = f.show();
    assert_eq!(snapshot["tasks"][0]["assessments"][0]["verdict"], "reject");
    assert_eq!(snapshot["tasks"][0]["assessments"][1]["verdict"], "accept");
    assert_eq!(snapshot["tasks"][0]["state"]["phase"], "accepted");
}
