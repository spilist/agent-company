#[path = "../testing/process.rs"]
mod process_support;
#[path = "../testing/requests.rs"]
mod requests;
use process_support::json as success;
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    process::{Command, Stdio},
};

struct Workspace {
    directory: tempfile::TempDir,
    store: PathBuf,
}

impl Workspace {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let store = directory.path().join("store");
        let fixture = Self { directory, store };
        for (id, engine) in [("worker-a", "codex"), ("worker-b", "claude")] {
            fixture.apply(id,"controller",json!({"operation":"register","session":id,"engine":engine,"provider_session":format!("fixture-{id}"),"label":id}));
        }
        fixture
    }
    fn command(&self, key: &str, actor: &str, command: Value) -> Command {
        let path = requests::write(self.directory.path(), key, actor, command);
        let mut process = Command::new(env!("CARGO_BIN_EXE_ac"));
        process
            .args(["workspace", "apply"])
            .arg(&self.store)
            .arg(path);
        process
    }
    fn apply(&self, key: &str, actor: &str, command: Value) -> Value {
        success(self.command(key, actor, command).output().unwrap())
    }
    fn open(&self) {
        self.apply("request","commander",json!({"operation":"open","title":"Recover browser intent","body":"  Original <script>alert(1)</script>\nKeep whitespace.  ","requirements":"A consumer can read the exact original after restart.","session":"worker-a"}));
    }
    fn show(&self) -> Value {
        success(
            Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["workspace", "show"])
                .arg(&self.store)
                .output()
                .unwrap(),
        )
    }
    fn basis(&self) -> Value {
        let v = self.show();
        let t = &v["journal"]["tasks"][0];
        json!({"mission_revision":1,"revision":t["state"]["revision"],"generation":t["state"]["generation"]})
    }
    fn reject(&self, key: &str, actor: &str, command: Value) {
        let before = self.show();
        let output = self.command(key, actor, command).output().unwrap();
        assert_eq!(
            output.status.code(),
            Some(2),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
        let after = self.show();
        for field in ["tasks", "missions", "entries"] {
            assert_eq!(before["journal"][field], after["journal"][field]);
        }
        assert_eq!(before["comments"], after["comments"]);
        assert_eq!(before["threads"], after["threads"]);
    }
}

#[test]
fn intake_preserves_original_and_only_assigned_session_can_report_for_commander_review() {
    let w = Workspace::new();
    w.open();
    let view = w.show();
    assert_eq!(
        view["journal"]["missions"][0]["revisions"][0]["original"]["content"][0]["text"],
        "  Original <script>alert(1)</script>\nKeep whitespace.  "
    );
    let take = json!({"operation":"take","task":"ws-request-task","expected":w.basis()});
    w.reject("wrong-worker", "worker-b", take.clone());
    w.reject("unknown-worker", "unknown", take.clone());
    w.apply("pickup", "worker-a", take.clone());
    w.apply("pickup", "worker-a", take);
    w.apply(
        "seen",
        "worker-a",
        json!({"operation":"acknowledge","task":"ws-request-task","comment":"request"}),
    );
    w.apply("report","worker-a",json!({"operation":"report","task":"ws-request-task","expected":w.basis(),"sortie":"ws-pickup","summary":"Preserved and recovered.","evidence":[{"reference":"workspace:request","observation":"Original bytes match."}]}));
    let assessment = json!({"operation":"assess","task":"ws-request-task","expected":w.basis(),"report":"ws-report","verdict":"accept","summary":"I recovered the original.","evidence":[{"reference":"workspace:request","observation":"Read the preserved original."}]});
    w.reject("self-accept", "worker-a", assessment.clone());
    w.apply("accept", "commander", assessment);
    assert_eq!(
        w.show()["journal"]["tasks"][0]["state"]["phase"],
        "accepted"
    );
    w.reject(
        "changed-retry",
        "commander",
        json!({"operation":"comment","task":"missing","body":"Not a real thread"}),
    );
}

#[test]
fn reassignment_and_requirement_changes_fence_old_pickups_and_reports() {
    let w = Workspace::new();
    w.open();
    w.apply(
        "pickup",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    let previous = w.basis();
    w.apply("reassign","commander",json!({"operation":"assign","task":"ws-request-task","expected":previous,"session":"worker-b","reason":"The commander delegated another session."}));
    w.reject("old-report","worker-a",json!({"operation":"report","task":"ws-request-task","expected":previous,"sortie":"ws-pickup","summary":"Late","evidence":[{"reference":"old","observation":"Old result"}]}));
    w.reject(
        "old-claim",
        "worker-b",
        json!({"operation":"take","task":"ws-request-task","expected":previous}),
    );
    w.apply(
        "new-pickup",
        "worker-b",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    w.apply("new-report","worker-b",json!({"operation":"report","task":"ws-request-task","expected":w.basis(),"sortie":"ws-new-pickup","summary":"New result","evidence":[{"reference":"new","observation":"New result"}]}));
    let review_basis = w.basis();
    w.apply("revision","commander",json!({"operation":"revise","task":"ws-request-task","expected":review_basis,"title":"Changed outcome","requirements":"New criteria","reason":"Intent clarified"}));
    w.reject("late-accept","commander",json!({"operation":"assess","task":"ws-request-task","expected":review_basis,"report":"ws-new-report","verdict":"accept","summary":"Old review","evidence":[{"reference":"new","observation":"Old review"}]}));
    assert_eq!(w.show()["journal"]["tasks"][0]["state"]["phase"], "ready");
    let inbox = success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "inbox"])
            .arg(&w.store)
            .arg("worker-a")
            .output()
            .unwrap(),
    );
    assert_eq!(inbox["journal"]["tasks"].as_array().unwrap().len(), 0);
}

#[test]
fn competing_processes_share_one_claim_and_lost_receipts_replay_without_mutation() {
    let w = Workspace::new();
    w.open();
    let expected = w.basis();
    let mut children = vec![];
    for i in 0..6 {
        children.push(
            w.command(
                &format!("race-{i}"),
                "worker-a",
                json!({"operation":"take","task":"ws-request-task","expected":expected}),
            )
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
        );
    }
    let outputs: Vec<_> = children
        .into_iter()
        .map(|child| child.wait_with_output().unwrap())
        .collect();
    assert_eq!(outputs.iter().filter(|o| o.status.success()).count(), 1);
    let comment =
        json!({"operation":"comment","task":"ws-request-task","body":"A receipt can be lost."});
    assert!(
        w.command("lost", "commander", comment.clone())
            .stdout(Stdio::null())
            .status()
            .unwrap()
            .success()
    );
    let before = w.show();
    w.apply("lost", "commander", comment);
    assert_eq!(before["comments"], w.show()["comments"]);
    w.reject(
        "lost",
        "commander",
        json!({"operation":"comment","task":"ws-request-task","body":"Changed payload"}),
    );
}

#[test]
fn failed_workspace_receipt_rolls_back_native_source_mission_task_and_assignment() {
    let w = Workspace::new();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch("CREATE TRIGGER reject_receipt BEFORE INSERT ON workspace_requests BEGIN SELECT RAISE(ABORT, 'fixture receipt failure'); END;").unwrap();
    w.reject("failed","commander",json!({"operation":"open","title":"Atomic request","body":"Never partly admitted","requirements":"No partial intake","session":"worker-a"}));
    for table in [
        "missions",
        "tasks",
        "journal",
        "workspace_threads",
        "workspace_comments",
    ] {
        let count: i64 = db
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0, "{table}");
    }
    db.execute_batch("DROP TRIGGER reject_receipt;").unwrap();
    w.open();
    assert_eq!(w.show()["journal"]["tasks"].as_array().unwrap().len(), 1);
}
