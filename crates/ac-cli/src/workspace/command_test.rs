#[path = "../testing/process.rs"]
mod process_support;
#[path = "../testing/requests.rs"]
mod requests;
use process_support::json as success;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

struct Workspace {
    directory: tempfile::TempDir,
    store: PathBuf,
    endpoint: String,
    server: Option<Child>,
}

fn import_records(w: &Workspace, log: &Path, records: &[Value]) -> String {
    std::fs::write(
        log,
        records.iter().map(|r| format!("{r}\n")).collect::<String>(),
    )
    .unwrap();
    let result = success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["conversations", "import-codex"])
            .arg(&w.store)
            .arg(log)
            .output()
            .unwrap(),
    );
    result[0]["snapshot"].as_str().unwrap().to_owned()
}

#[test]
fn authenticated_source_attestation_is_exact_idempotent_and_preserves_authority() {
    let mut w = Workspace::new();
    w.open();
    let before = w.show();
    let source = before["comments"][0]["source"].clone();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let encoded: String = db
        .query_row(
            "SELECT source FROM workspace_comments WHERE id='request'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let event: Value = serde_json::from_str(&encoded).unwrap();
    let digest: String = Sha256::digest(serde_json::to_vec(&event["content"]).unwrap())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let digest_result = success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "source-digest"])
            .arg(&w.store)
            .args([
                source["session"].as_str().unwrap(),
                source["event"].as_str().unwrap(),
                source["snapshot"].as_str().unwrap(),
            ])
            .output()
            .unwrap(),
    );
    assert_eq!(digest_result["content_digest"], digest);
    let evidence = json!([{"reference":"reviewed source","observation":"Commander observed the original input."}]);
    let cmd = json!({"operation":"attest_source","source":source,"content_digest":digest,"evidence":evidence});
    assert!(
        !w.command("other", "worker-a", cmd.clone())
            .output()
            .unwrap()
            .status
            .success()
    );
    let mut wrong = cmd.clone();
    wrong["content_digest"] = json!("0".repeat(64));
    assert!(
        !w.command("wrong", "commander", wrong)
            .output()
            .unwrap()
            .status
            .success()
    );
    let first = w.apply("attest", "commander", cmd.clone());
    let replay = w.apply("attest", "commander", cmd);
    assert_eq!(first, replay);
    assert_eq!(
        first["result"]["authority_effect"],
        "none; source enforcement is not enabled"
    );
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM workspace_source_observations",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
    assert_eq!(w.show()["grants"], before["grants"]);
    w.stop();
    w.start();
    let observation = success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "source-observation", &w.endpoint])
            .arg(w.credential("commander"))
            .arg("attest")
            .output()
            .unwrap(),
    );
    assert_eq!(observation["evidence"], evidence);
    assert_eq!(observation["selection"], "unknown");
    assert!(
        !Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "source-observation", &w.endpoint])
            .arg(w.credential("worker-a"))
            .arg("attest")
            .output()
            .unwrap()
            .status
            .success()
    );
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM workspace_source_observations",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
    assert_eq!(w.show()["grants"], before["grants"]);
}

#[test]
fn codex_source_attestation_checks_archive_identity_and_size_limit() {
    let w = Workspace::new();
    let log = w.directory.path().join("source.jsonl");
    let records = [
        json!({"type":"session_meta","payload":{"id":"source-session"}}),
        json!({"type":"response_item","timestamp":"2026-12-05T00:00:00Z","payload":{"type":"message","role":"user","id":"source-event","content":[{"type":"input_text","text":"original"}]}}),
    ];
    let snapshot_owned = import_records(&w, &log, &records);
    let snapshot = snapshot_owned.as_str();
    let digest_call = |session: &str, snapshot: &str| {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "source-digest"])
            .arg(&w.store)
            .args([session, "source-event", snapshot])
            .output()
            .unwrap()
    };
    let found = success(digest_call("source-session", snapshot));
    assert!(!digest_call("wrong-session", snapshot).status.success());
    let later_meta = w.directory.path().join("later-meta.jsonl");
    let later_records = [
        json!({"type":"unrelated"}),
        json!({"type":"session_meta","payload":{"id":"later-session"}}),
        json!({"type":"response_item","timestamp":"2026-12-05T00:00:00Z","payload":{"type":"message","role":"user","id":"source-event","content":[{"type":"input_text","text":"later metadata"}]}}),
    ];
    let later_snapshot = import_records(&w, &later_meta, &later_records);
    assert!(
        digest_call("later-session", &later_snapshot)
            .status
            .success()
    );
    let cmd = json!({"operation":"attest_source","source":{"session":"source-session","event":"source-event","snapshot":snapshot},"content_digest":found["content_digest"],"evidence":[{"reference":"original","observation":"Observed source"}]});
    assert_eq!(
        w.apply("codex-attest", "commander", cmd.clone())["result"]["kind"],
        "human_attestation"
    );
    let archive = rusqlite::Connection::open(w.store.join("conversations.sqlite3")).unwrap();
    assert_eq!(
        archive
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
    let original: String = archive.query_row("SELECT event_json FROM events WHERE session_id='source-session' AND event_id='source-event'", [], |r| r.get(0)).unwrap();
    let mut forged: Value = serde_json::from_str(&original).unwrap();
    forged["content"][0]["text"] = json!("forged");
    archive.execute("UPDATE events SET event_json=?1 WHERE session_id='source-session' AND event_id='source-event'", [forged.to_string()]).unwrap();
    let mismatch = digest_call("source-session", snapshot);
    assert!(!mismatch.status.success());
    assert!(String::from_utf8_lossy(&mismatch.stderr).contains("does not match"));
    archive.execute("UPDATE events SET event_json=?1 WHERE session_id='source-session' AND event_id='source-event'", [&original]).unwrap();
    let (line, sequence): (i64, i64) = archive
        .query_row(
            "SELECT line,event_sequence FROM occurrences WHERE snapshot=?1",
            [snapshot],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    archive
        .execute("DELETE FROM occurrences WHERE snapshot=?1", [snapshot])
        .unwrap();
    for index in 0..33 {
        let id = if index == 0 {
            "d".repeat(100_000)
        } else {
            format!("dummy-{index:02}")
        };
        archive.execute("INSERT INTO snapshots(digest,original_path,session_id,source_bytes,consumed_bytes,records,selected_events) VALUES (?1,'fixture','source-session',0,0,0,0)", [&id]).unwrap();
        archive
            .execute(
                "INSERT INTO occurrences(snapshot,line,event_sequence) VALUES (?1,1,?2)",
                rusqlite::params![id, sequence],
            )
            .unwrap();
    }
    archive
        .execute(
            "INSERT INTO occurrences(snapshot,line,event_sequence) VALUES (?1,?2,?3)",
            rusqlite::params![snapshot, line, sequence],
        )
        .unwrap();
    assert!(digest_call("source-session", snapshot).status.success());
    assert_eq!(
        w.apply("indexed-attest", "commander", cmd.clone())["result"]["kind"],
        "human_attestation"
    );
    archive
        .execute_batch("DROP INDEX occurrence_exact_source;")
        .unwrap();
    let unavailable = digest_call("source-session", snapshot);
    assert!(!unavailable.status.success());
    assert!(String::from_utf8_lossy(&unavailable.stderr).contains("membership is unknown"));
    assert!(
        !w.command("bounded-attest", "commander", cmd)
            .output()
            .unwrap()
            .status
            .success()
    );
    w.apply("still-responsive", "commander", json!({"operation":"register","session":"other","engine":"codex","provider_session":"other-native","label":"Other"}));
    let oversized = "a".repeat(64);
    let file =
        std::fs::File::create(w.store.join("sources").join(format!("{oversized}.jsonl"))).unwrap();
    file.set_len(8 * 1024 * 1024 + 1).unwrap();
    let out = digest_call("source-session", &oversized);
    assert!(!out.status.success());
}

#[test]
fn large_snapshot_digest_streams_but_attestation_remains_withheld() {
    let w = Workspace::new();
    let log = w.directory.path().join("large-source.jsonl");
    let records = [
        json!({"type":"session_meta","payload":{"id":"large-session"}}),
        json!({"type":"response_item","timestamp":"2026-12-05T00:00:00Z","payload":{"type":"message","role":"user","id":"request","content":[{"type":"input_text","text":"original"}]}}),
        json!({"type":"unrelated","payload":{"padding":"x".repeat(9 * 1024 * 1024)}}),
    ];
    let snapshot_owned = import_records(&w, &log, &records);
    let snapshot = snapshot_owned.as_str();
    let output = success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "source-digest"])
            .arg(&w.store)
            .args(["large-session", "request", snapshot])
            .output()
            .unwrap(),
    );
    let cmd = json!({"operation":"attest_source","source":{"session":"large-session","event":"request","snapshot":snapshot},"content_digest":output["content_digest"],"evidence":[{"reference":"original","observation":"Observed source"}]});
    let denied = w
        .command("large-attest", "commander", cmd)
        .output()
        .unwrap();
    assert!(!denied.status.success());
    assert!(String::from_utf8_lossy(&denied.stderr).contains("8 MiB"));
}

impl Workspace {
    fn empty() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let store = directory.path().join("store");
        Self {
            directory,
            store,
            endpoint: String::new(),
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
        // Keep other fixtures from selecting this port until this server binds it.
        static START: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _start = START.lock().unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        self.endpoint = format!("http://{address}/agent-company");
        let assets = self.directory.path().join("assets");
        std::fs::create_dir_all(&assets).unwrap();
        std::fs::write(assets.join("index.html"), "Fixture").unwrap();
        let origin = self.endpoint.trim_end_matches("/agent-company");
        let mut server = Command::new(env!("CARGO_BIN_EXE_ac"));
        server.env("AC_COMMANDER_LOGIN", "commander@fixture.test");
        if !self.directory.path().join("root-proxy").exists() {
            use std::os::unix::fs::MetadataExt;
            let uid = std::fs::metadata(self.directory.path()).unwrap().uid();
            server.env("AC_IDENTITY_PROXY_UID", uid.to_string());
        }
        match std::fs::read_to_string(self.directory.path().join("overlord")) {
            Ok(base) => server.env("AC_OVERLORD", base),
            Err(_) => server.env_remove("AC_OVERLORD"),
        };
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

#[path = "command_test/files_http.rs"]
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
    assert_eq!(
        w.show()["threads"][0]["status"]["label"],
        "Work · In progress"
    );
    w.apply(
        "seen",
        "worker-a",
        json!({"operation":"acknowledge","thread":"ws-request-task","comment":"request"}),
    );
    w.apply("report","worker-a",json!({"operation":"report","task":"ws-request-task","expected":w.basis(),"sortie":"ws-pickup","summary":"Preserved and recovered.","evidence":[{"reference":"workspace:request","observation":"Original bytes match."}]}));
    assert_eq!(
        w.show()["threads"][0]["status"],
        json!({"state":"your_assessment","label":"Your assessment","needs_me":true})
    );
    let owner = success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "show"])
            .arg(&w.endpoint)
            .arg(w.credential("worker-a"))
            .output()
            .unwrap(),
    );
    assert_eq!(
        owner["threads"][0]["status"],
        json!({"state":"work","label":"Work · Needs consumer assessment","needs_me":false})
    );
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
    assert_eq!(published["status"], "Current · verified");
    assert_eq!(view["threads"][0]["status"]["label"], "Work · Complete");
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
    assert_eq!(
        changed["wiki"]["publications"][0]["status"],
        "File different · unverified"
    );
    assert_eq!(changed["threads"][0]["status"]["state"], "knowledge_stale");
    std::fs::write(&path, original).unwrap();
    w.apply("after-adoption","commander",json!({"operation":"comment","thread":"ws-request-task","body":"Input the adopted knowledge has not read."}));
    let marks: Vec<_> = w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["mark"].clone())
        .collect();
    assert_eq!(marks, [json!("covered"), json!("uncovered")]);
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

#[path = "command_test/delegation.rs"]
mod delegation;

#[path = "command_test/migration.rs"]
mod migration;

#[path = "command_test/delivery.rs"]
mod delivery;

#[path = "command_test/conversation.rs"]
mod conversation;

#[path = "command_test/duty.rs"]
mod duty;

#[cfg(unix)]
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

fn identity(w: &Workspace, headers: &str) -> (String, String) {
    get(w, "identity", headers)
}

fn get(w: &Workspace, route: &str, headers: &str) -> (String, String) {
    use std::io::{Read, Write};
    let address = w
        .endpoint
        .trim_start_matches("http://")
        .trim_end_matches("/agent-company");
    let mut stream = std::net::TcpStream::connect(address).unwrap();
    stream.write_all(format!("GET /agent-company/api/{route} HTTP/1.1\r\nHost: localhost\r\n{headers}Connection: close\r\n\r\n").as_bytes()).unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).unwrap();
    let (head, body) = reply.split_once("\r\n\r\n").unwrap();
    (head.lines().next().unwrap().into(), body.into())
}

#[test]
fn only_the_configured_tailnet_login_receives_the_commander_credential() {
    let w = Workspace::new();
    let login = "Tailscale-User-Login: commander@fixture.test\r\n";
    for refused in [
        String::new(),
        "Tailscale-User-Login: visitor@fixture.test\r\n".into(),
        "Tailscale-User-Login: Commander@fixture.test\r\n".into(),
        format!("{login}Tailscale-User-Login: visitor@fixture.test\r\n"),
    ] {
        let (status, body) = identity(&w, &refused);
        assert!(status.contains("404"), "{refused:?} {status}");
        assert!(!body.contains("credential"));
    }
    let (status, body) = identity(&w, &format!("{login}Origin: https://elsewhere.test\r\n"));
    assert!(status.contains("403"), "{status}");
    assert!(!body.contains("credential"));
    let (status, body) = identity(&w, &format!("{login}Sec-Fetch-Site: cross-site\r\n"));
    assert!(status.contains("403"), "{status}");
    assert!(!body.contains("credential"));
    let (status, _) = get(&w, "state", login);
    assert!(status.contains("401"), "{status}");
    let (status, body) = identity(&w, login);
    assert!(status.contains("200"), "{status}");
    let start = body.find('{').unwrap();
    let end = body.rfind('}').unwrap();
    let granted: Value = serde_json::from_str(&body[start..=end]).unwrap();
    assert_eq!(
        granted["credential"].as_str().unwrap(),
        std::fs::read_to_string(w.credential("commander")).unwrap()
    );
}

#[test]
fn a_local_client_that_is_not_the_proxy_user_receives_no_credential() {
    use std::os::unix::fs::MetadataExt;
    let mut w = Workspace::empty();
    std::fs::write(w.directory.path().join("root-proxy"), "").unwrap();
    if std::fs::metadata(w.directory.path()).unwrap().uid() == 0 {
        return;
    }
    w.start();
    let (status, body) = identity(&w, "Tailscale-User-Login: commander@fixture.test\r\n");
    assert!(status.contains("404"), "{status}");
    assert!(!body.contains("credential"));
}

#[test]
fn a_source_keeps_its_own_standing_readings_and_silence_turns_them_unknown() {
    let w = Workspace::new();
    let report = |key: &str, actor: &str, valid: u64, readings: Value| {
        w.apply(
            key,
            actor,
            json!({"operation":"observe","valid_seconds":valid,"readings":readings}),
        )
    };
    let first = report(
        "watch-1",
        "worker-a",
        600,
        json!([{"subject":"main branch","level":"ok","summary":""},{"subject":"deployment","level":"attention","summary":"waiting 70 minutes"}]),
    );
    assert_eq!(first["result"]["changed"].as_array().unwrap().len(), 2);
    report(
        "watch-other",
        "worker-b",
        600,
        json!([{"subject":"main branch","level":"attention","summary":"another view"}]),
    );
    let listed: Vec<_> = w.show()["conditions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["level"].clone(), c["subject"].clone()))
        .collect();
    assert_eq!(
        listed,
        [
            (json!("attention"), json!("deployment")),
            (json!("attention"), json!("main branch")),
            (json!("ok"), json!("main branch"))
        ]
    );
    let shown = |source: &str, subject: &str| {
        w.show()["conditions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["session"] == source && c["subject"] == subject)
            .cloned()
    };
    let deployment = shown("worker-a", "deployment").unwrap();
    assert_eq!(deployment["level"], "attention");
    assert_eq!(deployment["stale"], false);
    let second = report(
        "watch-2",
        "worker-a",
        1,
        json!([{"subject":"deployment","level":"attention","summary":"waiting 75 minutes"},{"subject":"runner","level":"ok","summary":""}]),
    );
    assert_eq!(
        second["result"]["changed"],
        json!([{"subject":"runner","level":"ok"}])
    );
    assert_eq!(second["result"]["removed"], json!(["main branch"]));
    let later = shown("worker-a", "deployment").unwrap();
    assert_eq!(later["since"], deployment["since"]);
    assert_eq!(later["summary"], "waiting 75 minutes");
    assert!(shown("worker-a", "main branch").is_none());
    assert_eq!(
        shown("worker-b", "main branch").unwrap()["level"],
        "attention"
    );
    std::thread::sleep(std::time::Duration::from_millis(2100));
    let silent = shown("worker-a", "runner").unwrap();
    assert_eq!(silent["level"], "unknown");
    assert_eq!(silent["reported"], "ok");
    assert_eq!(silent["stale"], true);
    assert_eq!(shown("worker-b", "main branch").unwrap()["stale"], false);
    let recovered = report(
        "watch-3",
        "worker-a",
        600,
        json!([{"subject":"deployment","level":"ok","summary":""}]),
    );
    assert_eq!(
        recovered["result"]["changed"],
        json!([{"subject":"deployment","level":"ok"}])
    );
    assert_ne!(
        shown("worker-a", "deployment").unwrap()["since"],
        deployment["since"]
    );
    for (key, actor, valid, readings) in [
        ("as-commander", "commander", 600, json!([])),
        ("too-long", "worker-a", 86401, json!([])),
        (
            "twice",
            "worker-a",
            600,
            json!([{"subject":"a","level":"ok","summary":""},{"subject":"a","level":"ok","summary":""}]),
        ),
        (
            "two-lines",
            "worker-a",
            600,
            json!([{"subject":"a","level":"ok","summary":"one\ntwo"}]),
        ),
    ] {
        let refused = w
            .command(
                key,
                actor,
                json!({"operation":"observe","valid_seconds":valid,"readings":readings}),
            )
            .output()
            .unwrap();
        assert!(!refused.status.success(), "{key}");
    }
    assert_eq!(w.show()["delivery"]["pending"], json!([]));
    assert_eq!(w.show()["comments"], json!([]));
}

#[test]
fn watch_reports_each_check_by_its_exit_status_and_a_broken_check_as_unknown() {
    let w = Workspace::new();
    let checks = w.directory.path().join("checks.json");
    let write = |deployment: &str| {
        std::fs::write(
            &checks,
            json!({"every_seconds":5,"valid_seconds":600,"checks":[
                {"subject":"main branch","command":["sh","-c","exit 0"]},
                {"subject":"deployment","command":["sh","-c",deployment]},
                {"subject":"runner","command":["sh","-c","exit 7"]},
                {"subject":"queue","command":["/nonexistent/check"]}
            ]})
            .to_string(),
        )
        .unwrap();
    };
    let once = || {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "watch"])
            .arg(&w.endpoint)
            .arg(w.credential("worker-a"))
            .arg(&checks)
            .arg("--once")
            .output()
            .unwrap()
    };
    let watch = || {
        let output = once();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        w.show()["conditions"].clone()
    };
    write("printf '\\n  waiting 70 minutes \\nsecond line\\n'; exit 1");
    let first = watch();
    let level = |all: &Value, subject: &str| {
        all.as_array()
            .unwrap()
            .iter()
            .find(|c| c["subject"] == subject)
            .unwrap()
            .clone()
    };
    assert_eq!(level(&first, "main branch")["level"], "ok");
    assert_eq!(level(&first, "deployment")["level"], "attention");
    assert_eq!(level(&first, "deployment")["summary"], "waiting 70 minutes");
    assert_eq!(level(&first, "runner")["level"], "unknown");
    assert_eq!(level(&first, "queue")["level"], "unknown");
    assert_eq!(first.as_array().unwrap().len(), 4);
    // A summary cut at the limit must not leave the space that would refuse the whole report,
    // and a helper left holding the output must not hold the watcher past the limit.
    let long = format!("printf '{} b\\n'; sleep 30 & exit 1", "a".repeat(299));
    write(&long);
    let started = std::time::Instant::now();
    let cut = watch();
    assert_eq!(level(&cut, "deployment")["level"], "unknown");
    assert!(started.elapsed() < std::time::Duration::from_secs(25));
    write(&format!("printf '{} b\\n'; exit 1", "a".repeat(299)));
    let cut = watch();
    assert_eq!(level(&cut, "deployment")["summary"], "a".repeat(299));
    write("exit 0");
    let second = watch();
    assert_eq!(level(&second, "deployment")["level"], "ok");
    assert_ne!(
        level(&second, "deployment")["since"],
        level(&first, "deployment")["since"]
    );
    assert_eq!(
        level(&second, "main branch")["since"],
        level(&first, "main branch")["since"]
    );
    std::fs::write(&checks, json!({"every_seconds":60,"valid_seconds":90,"checks":[{"subject":"a","command":["true"]}]}).to_string()).unwrap();
    let refused = once();
    assert!(!refused.status.success());
    assert_eq!(w.show()["comments"], json!([]));
}

#[test]
fn upgrade_backs_up_what_changes_switches_the_release_and_keeps_two_releases_and_three_backups() {
    use std::os::unix::fs::PermissionsExt;
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let store = root.join("store");
    for made in [
        "evidence",
        "runtime/releases/old-a",
        "runtime/releases/old-b",
        "credentials",
        "backups",
    ] {
        std::fs::create_dir_all(store.join(made)).unwrap();
    }
    for index in 0..4 {
        std::fs::create_dir_all(
            store.join(format!("backups/000000000{index}-before-aaaaaaaaaaaa")),
        )
        .unwrap();
    }
    std::fs::create_dir_all(store.join("backups/before-something-else")).unwrap();
    std::fs::write(store.join("journal.sqlite3"), "journal").unwrap();
    std::fs::write(store.join("credentials/a.key"), "secret").unwrap();
    std::fs::write(store.join("evidence/large"), "write-once").unwrap();
    std::os::unix::fs::symlink(
        store.join("runtime/releases/old-b"),
        store.join("runtime/current"),
    )
    .unwrap();
    let settings = root.join("workspace.env");
    std::fs::write(&settings, "AC_STORE=x\nAC_ASSETS=/old\nAC_BIND=y\n").unwrap();
    let assets = root.join("assets");
    std::fs::create_dir_all(assets.join("_app")).unwrap();
    std::fs::write(assets.join("index.html"), "page").unwrap();
    let log = root.join("systemctl.log");
    let fake = root.join("systemctl");
    // The second unit is inactive on the first two checks, like a connector waiting for its restart.
    std::fs::write(&fake, format!("#!/bin/sh\necho \"$*\" >> {log}\ncase \"$2\" in\n  list-units) printf 'agent-company-workspace.service loaded active running x\\nagent-company-watch@a.service loaded active running y\\n' ;;\n  is-active) [ \"$4\" = agent-company-watch@a.service ] && [ \"$(grep -c 'is-active --quiet agent-company-watch' {log})\" -lt 2 ] && exit 3; [ -e {down} ] && exit 3 ;;\nesac\nexit 0\n", log = log.display(), down = root.join("down").display())).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let upgrade = |revision: &str| {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .env("AC_SYSTEMCTL", &fake)
            .env("AC_UPGRADE_WAIT_SECONDS", "4")
            .args(["workspace", "upgrade"])
            .args([&store, &settings, &assets])
            .arg(revision)
            .output()
            .unwrap()
    };
    let names = |path: &str| {
        let mut found: Vec<String> = std::fs::read_dir(store.join(path))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        found.sort();
        found
    };
    let done = upgrade("0123456789abcdef");
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    assert_eq!(names("runtime/releases"), ["0123456789abcdef", "old-b"]);
    let current = std::fs::read_link(store.join("runtime/current")).unwrap();
    assert!(current.ends_with("0123456789abcdef"));
    assert!(current.join("ac").is_file() && current.join("workspace/index.html").is_file());
    assert_eq!(
        std::fs::read_to_string(&settings).unwrap(),
        format!(
            "AC_STORE=x\nAC_BIND=y\nAC_ASSETS={}\n",
            current.join("workspace").display()
        )
    );
    let backups = names("backups");
    assert_eq!(backups.len(), 4, "{backups:?}");
    assert!(backups.contains(&"before-something-else".to_string()));
    assert!(!backups.contains(&"0000000000-before-aaaaaaaaaaaa".to_string()));
    let newest = store.join("backups").join(
        backups
            .iter()
            .rfind(|n| n.ends_with("-before-0123456789ab"))
            .unwrap(),
    );
    assert_eq!(
        std::fs::read_to_string(newest.join("store/journal.sqlite3")).unwrap(),
        "journal"
    );
    assert_eq!(
        std::fs::read_to_string(newest.join("store/credentials/a.key")).unwrap(),
        "secret"
    );
    assert!(!newest.join("store/evidence").exists() && !newest.join("store/runtime").exists());
    assert!(
        std::fs::read_to_string(newest.join("previous-release"))
            .unwrap()
            .contains("old-b")
    );
    let calls = std::fs::read_to_string(&log).unwrap();
    let stop = calls
        .find("--user stop agent-company-workspace.service agent-company-watch@a.service")
        .unwrap();
    assert!(
        stop < calls
            .find("--user start agent-company-workspace.service")
            .unwrap()
    );
    std::fs::write(root.join("down"), "").unwrap();
    let failed = upgrade("fedcba9876543210");
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("nothing was removed"));
    assert_eq!(
        names("runtime/releases"),
        ["0123456789abcdef", "fedcba9876543210", "old-b"]
    );
    assert!(!upgrade("short").status.success());
}
