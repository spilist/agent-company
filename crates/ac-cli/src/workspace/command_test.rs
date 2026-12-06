#[path = "../testing/process.rs"]
mod process_support;
#[path = "../testing/requests.rs"]
mod requests;
use process_support::json as success;
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    process::{Child, Command, Stdio},
};

struct Workspace {
    directory: tempfile::TempDir,
    store: PathBuf,
    endpoint: String,
    server: Option<Child>,
}

impl Workspace {
    fn empty() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let store = directory.path().join("store");
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        let endpoint = format!("http://{address}/agent-company");
        Self {
            directory,
            store,
            endpoint,
            server: None,
        }
    }
    fn new() -> Self {
        let mut fixture = Self::empty();
        fixture.start();
        for (id, engine) in [("worker-a", "codex"), ("worker-b", "claude")] {
            fixture.apply(id,"commander",json!({"operation":"register","session":id,"engine":engine,"provider_session":format!("fixture-{id}"),"label":id}));
            assert!(
                Command::new(env!("CARGO_BIN_EXE_ac"))
                    .args(["workspace", "key"])
                    .arg(&fixture.store)
                    .arg(id)
                    .output()
                    .unwrap()
                    .status
                    .success()
            );
        }
        fixture
    }
    fn start(&mut self) {
        let assets = self.directory.path().join("assets");
        std::fs::create_dir_all(&assets).unwrap();
        std::fs::write(assets.join("index.html"), "Fixture").unwrap();
        let origin = self.endpoint.trim_end_matches("/agent-company");
        let mut server = Command::new(env!("CARGO_BIN_EXE_ac"));
        let files = self.directory.path().join("files.json");
        if files.exists() {
            server.env("AC_FILES_CONFIG", files);
        }
        self.server = Some(
            server
                .args(["workspace", "serve"])
                .arg(&self.store)
                .arg(assets)
                .arg(origin.trim_start_matches("http://"))
                .arg(origin)
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        for _ in 0..100 {
            if self.store.join("commander.key").exists()
                && std::net::TcpStream::connect(origin.trim_start_matches("http://")).is_ok()
            {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("Server did not start");
    }
    fn stop(&mut self) {
        if let Some(mut child) = self.server.take() {
            child.kill().unwrap();
            child.wait().unwrap();
        }
    }
    fn credential(&self, actor: &str) -> PathBuf {
        if actor == "commander" {
            self.store.join("commander.key")
        } else {
            self.store.join("credentials").join(format!("{actor}.key"))
        }
    }
    fn command(&self, key: &str, actor: &str, command: Value) -> Command {
        let path = self.directory.path().join(format!("{key}.json"));
        std::fs::write(&path, json!({"key":key,"command":command}).to_string()).unwrap();
        let mut process = Command::new(env!("CARGO_BIN_EXE_ac"));
        process
            .args(["workspace", "apply"])
            .arg(&self.endpoint)
            .arg(self.credential(actor))
            .arg(path);
        process
    }
    fn apply(&self, key: &str, actor: &str, command: Value) -> Value {
        success(self.command(key, actor, command).output().unwrap())
    }
    fn open(&self) {
        self.apply("request","commander",json!({"operation":"open","title":"Recover browser intent","body":"  Original <script>alert(1)</script>\nKeep whitespace.  ","requirements":"A consumer can read the exact original after restart.","session":"worker-a","consumer":"commander"}));
        let source = self.show()["comments"][0]["source"].clone();
        for id in ["worker-a", "worker-b"] {
            self.apply(&format!("grant-{id}"),"commander",json!({"operation":"grant","session":id,"scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Fixture execution authority"}));
        }
    }
    fn show(&self) -> Value {
        success(
            Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["workspace", "show"])
                .arg(&self.endpoint)
                .arg(self.credential("commander"))
                .output()
                .unwrap(),
        )
    }
    fn stored_proposal(&self, id: &str) -> Value {
        self.show()["wiki"]["proposals"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == id)
            .unwrap()
            .clone()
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

#[path = "files/http_test.rs"]
mod file_tests;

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
        json!({"operation":"acknowledge","thread":"ws-request-task","comment":"request"}),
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
        json!({"operation":"comment","thread":"missing","body":"Not a real thread"}),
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
    w.apply("reassign","commander",json!({"operation":"assign","thread":"ws-request-task","generation":w.show()["threads"][0]["generation"],"expected":previous,"session":"worker-b","reason":"The commander delegated another session."}));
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
    w.apply("revision","commander",json!({"operation":"revise","task":"ws-request-task","expected":review_basis,"title":"Changed outcome","requirements":"New criteria","consumer":"commander","reason":"Intent clarified"}));
    w.reject("late-accept","commander",json!({"operation":"assess","task":"ws-request-task","expected":review_basis,"report":"ws-new-report","verdict":"accept","summary":"Old review","evidence":[{"reference":"new","observation":"Old review"}]}));
    assert_eq!(w.show()["journal"]["tasks"][0]["state"]["phase"], "ready");
    let inbox = success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "inbox"])
            .arg(&w.endpoint)
            .arg(w.credential("worker-a"))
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
        json!({"operation":"comment","thread":"ws-request-task","body":"A receipt can be lost."});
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
        json!({"operation":"comment","thread":"ws-request-task","body":"Changed payload"}),
    );
}

#[test]
fn failed_workspace_receipt_rolls_back_native_source_mission_task_and_assignment() {
    let w = Workspace::new();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch("CREATE TRIGGER reject_receipt BEFORE INSERT ON workspace_requests BEGIN SELECT RAISE(ABORT, 'fixture receipt failure'); END;").unwrap();
    w.reject("failed","commander",json!({"operation":"open","title":"Atomic request","body":"Never partly admitted","requirements":"No partial intake","session":"worker-a","consumer":"commander"}));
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

impl Workspace {
    fn accepted(&self) {
        self.open();
        self.apply(
            "pickup",
            "worker-a",
            json!({"operation":"take","task":"ws-request-task","expected":self.basis()}),
        );
        self.apply("report", "worker-a", json!({"operation":"report","task":"ws-request-task","expected":self.basis(),"sortie":"ws-pickup","summary":"Recovered the original.","evidence":[{"reference":"fixture","observation":"Compared bytes after restart."}]}));
        self.apply("accepted", "commander", json!({"operation":"assess","task":"ws-request-task","expected":self.basis(),"report":"ws-report","verdict":"accept","summary":"Original recovered.","evidence":[{"reference":"fixture","observation":"Read the preserved original."}]}));
    }
    fn proposal(&self, title: &str, previous: Option<&str>) -> Value {
        let mut basis = self.show()["threads"][0]["basis"].clone();
        basis["previous"] = json!(previous);
        json!({"operation":"propose","thread":"ws-request-task","basis":basis,"critique":{"required":0,"reason":"Routine fixture conclusion","exception":null},"title":title,"markdown":"The conclusion survives restart.\n\n<script>window.injected=true</script>\n\n[bad](javascript:alert(1))\n![remote](https://example.test/track)"})
    }
    fn publish(&self, proposal: &str) -> Value {
        json!({"operation":"publish","thread":"ws-request-task","proposal":proposal,"digest":self.show()["wiki"]["proposals"].as_array().unwrap().iter().find(|p|p["id"]==proposal).unwrap()["digest"]})
    }
}

#[test]
fn publication_recovers_after_file_creation_and_tracks_edits_and_reopened_work() {
    let w = Workspace::new();
    w.accepted();
    w.apply("proposal", "worker-a", w.proposal("Recovery result", None));
    let command = w.publish("proposal");
    w.reject("self-publish", "worker-a", command.clone());
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch("CREATE TRIGGER interrupt_adoption BEFORE INSERT ON workspace_wiki_heads BEGIN SELECT RAISE(ABORT, 'fixture interruption after file creation'); END;").unwrap();
    let output = w
        .command("publication", "commander", command.clone())
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("retry the identical publish request")
    );
    let view = w.show();
    assert_eq!(view["wiki"]["publications"][0]["state"], "pending");
    assert_eq!(view["wiki"]["publications"][0]["observation"], "matching");
    let path = w
        .store
        .join(view["wiki"]["publications"][0]["path"].as_str().unwrap());
    let original = std::fs::read(&path).unwrap();
    let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
    db.execute_batch("DROP TRIGGER interrupt_adoption;")
        .unwrap();
    let receipt = w.apply("publication", "commander", command.clone());
    assert_eq!(receipt, w.apply("publication", "commander", command));
    assert_eq!(
        modified,
        std::fs::metadata(&path).unwrap().modified().unwrap()
    );
    let view = w.show();
    let published = &view["wiki"]["publications"][0];
    assert_eq!(published["current"], true);
    let html = published["html"].as_str().unwrap();
    assert!(!html.contains("script") && !html.contains("javascript:") && !html.contains("<img"));
    assert_eq!(view["wiki"]["publications"].as_array().unwrap().len(), 1);
    std::fs::write(&path, "External change").unwrap();
    let changed = w.show();
    assert_eq!(
        changed["wiki"]["publications"][0]["observation"],
        "different"
    );
    assert_eq!(changed["wiki"]["publications"][0]["current"], false);
    std::fs::write(&path, original).unwrap();
    w.apply("reopen", "commander", json!({"operation":"revise","task":"ws-request-task","expected":w.basis(),"title":"Reconsider","requirements":"New evidence","consumer":"commander","reason":"The operating condition changed."}));
    assert_eq!(w.show()["wiki"]["publications"][0]["current"], false);
}

#[test]
fn competing_publications_have_one_successor_and_stale_proposals_are_rejected() {
    let w = Workspace::new();
    w.accepted();
    for key in ["proposal-a", "proposal-b"] {
        w.apply(key, "worker-a", w.proposal(key, None));
    }
    let children: Vec<_> = ["a", "b"]
        .into_iter()
        .map(|id| {
            w.command(
                &format!("publish-{id}"),
                "commander",
                w.publish(&format!("proposal-{id}")),
            )
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
        })
        .collect();
    let outputs: Vec<_> = children
        .into_iter()
        .map(|c| c.wait_with_output().unwrap())
        .collect();
    assert_eq!(outputs.iter().filter(|o| o.status.success()).count(), 1);
    let view = w.show();
    assert_eq!(view["wiki"]["publications"].as_array().unwrap().len(), 1);
    w.reject("stale-proposal", "commander", w.proposal("Old base", None));
    w.apply(
        "foreign-proposal",
        "worker-b",
        w.proposal(
            "Not assigned",
            Some(view["wiki"]["publications"][0]["id"].as_str().unwrap()),
        ),
    );
}

#[test]
fn conflicting_files_and_directory_symlinks_are_preserved_without_adoption() {
    let w = Workspace::new();
    w.accepted();
    w.apply(
        "proposal",
        "worker-a",
        w.proposal("Protected conclusion", None),
    );
    let directory = w
        .store
        .join("wiki/thread-ws-request-task/publication-proposal");
    std::fs::create_dir_all(&directory).unwrap();
    let file = directory.join("Protected conclusion.md");
    std::fs::write(&file, "Another editor's bytes").unwrap();
    w.reject("conflict", "commander", w.publish("proposal"));
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "Another editor's bytes"
    );
    assert_eq!(w.show()["wiki"]["publications"][0]["state"], "conflict");
    assert_eq!(w.show()["wiki"]["publications"][0]["head"], false);
    #[cfg(unix)]
    {
        w.apply(
            "symlink-proposal",
            "worker-a",
            w.proposal("Linked conclusion", None),
        );
        let outside = w.directory.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::os::unix::fs::symlink(
            &outside,
            w.store
                .join("wiki/thread-ws-request-task/publication-symlink-proposal"),
        )
        .unwrap();
        w.reject(
            "symlink-publication",
            "commander",
            w.publish("symlink-proposal"),
        );
        assert_eq!(std::fs::read_dir(outside).unwrap().count(), 0);
    }
}

#[test]
fn pending_publication_cannot_adopt_after_mission_changes() {
    let mut w = Workspace::new();
    w.accepted();
    w.apply(
        "proposal",
        "commander",
        w.proposal("Reconsidered conclusion", None),
    );
    let publish = w.publish("proposal");
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch("CREATE TRIGGER stop_adoption BEFORE INSERT ON workspace_wiki_heads BEGIN SELECT RAISE(ABORT, 'fixture storage error'); END;").unwrap();
    w.reject("pending", "commander", publish.clone());
    let revision = requests::write(
        w.directory.path(),
        "mission-change",
        "commander",
        json!({"operation":"revise_mission","mission":"ws-request-mission","expected_revision":1,"title":"Revised mission","intent":"A new operating condition","source":w.show()["journal"]["missions"][0]["revisions"][0]["source"]}),
    );
    w.stop();
    success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["journal", "apply"])
            .arg(&w.store)
            .arg(revision)
            .output()
            .unwrap(),
    );
    db.execute_batch("DROP TRIGGER stop_adoption;").unwrap();
    w.start();
    w.reject("pending", "commander", publish);
    let view = w.show();
    assert_eq!(view["wiki"]["publications"][0]["state"], "superseded");
    assert_eq!(view["wiki"]["publications"][0]["head"], false);
}

impl Drop for Workspace {
    fn drop(&mut self) {
        self.stop();
    }
}

#[path = "delegation_test.rs"]
mod delegation;

#[path = "migration_test.rs"]
mod migration;

#[path = "delivery/command_test.rs"]
mod delivery;

#[path = "conversation_test.rs"]
mod conversation;

#[test]
fn provider_registration_is_visible_after_restart_without_enabling_delivery() {
    let mut w = Workspace::new();
    let old = w.show()["sessions"].clone();
    for (id, kind) in [
        ("muse-one", "muse"),
        ("open-one", "opencode"),
        ("future-one", "future-cli2"),
    ] {
        let command = json!({"operation":"register","session":id,"engine":kind,"provider_session":format!("native-{id}"),"label":id});
        let first = w.apply(id, "commander", command.clone());
        assert_eq!(first, w.apply(id, "commander", command));
        assert!(!w.command(id,"commander",json!({"operation":"register","session":id,"engine":"changed","provider_session":"changed","label":id})).output().unwrap().status.success());
    }
    for (i, kind) in ["", "A", "a-", "a--b", "a/b", "한"].iter().enumerate() {
        assert!(!w.command(&format!("bad-{i}"),"commander",json!({"operation":"register","session":format!("bad-{i}"),"engine":kind,"provider_session":"p","label":"bad"})).output().unwrap().status.success());
    }
    assert!(!w.command("no-authority","worker-a",json!({"operation":"register","session":"evil","engine":"muse","provider_session":"p","label":"bad"})).output().unwrap().status.success());
    w.stop();
    w.start();
    let sessions = w.show()["sessions"].as_array().unwrap().clone();
    for row in old.as_array().unwrap() {
        assert!(sessions.contains(row));
    }
    for kind in ["muse", "opencode", "future-cli2"] {
        assert!(sessions.iter().any(|s| s["engine"] == kind));
    }
}
