#[path = "../../testing/executable.rs"]
pub mod executable;

use super::{overlord::Overlord, server::Workspace, success};
use ac_agents::file_lock::FileLock;
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};
use ureq::http::{Response, StatusCode};

impl Workspace {
    pub(super) fn new() -> Self {
        let mut fixture = Self::empty();
        fixture.start();
        for (id, engine) in [("worker-a", "codex"), ("worker-b", "claude")] {
            fixture.apply(id,"commander",json!({"operation":"register","session":id,"engine":engine,"provider_session":format!("fixture-{id}"),"label":id}));
            fixture.issue_key(id);
        }
        fixture
    }
    pub(crate) fn issue_key(&self, session: &str) {
        let mut key = Command::new(env!("CARGO_BIN_EXE_ac"));
        key.args(["workspace", "key"]).arg(&self.store).arg(session);
        assert!(key.output().unwrap().status.success());
    }
    pub(super) fn credential(&self, actor: &str) -> PathBuf {
        if ["commander", "administration"].contains(&actor) {
            self.store.join(format!("{actor}.key"))
        } else {
            self.store.join("credentials").join(format!("{actor}.key"))
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn wake_command(
        &self,
        stand: &Overlord,
        endpoint: &str,
        state: &Path,
        credential: &str,
        repository: &Path,
        cli: &str,
        bin: &Path,
    ) -> Command {
        let home = self.directory.path().join("wake-home");
        for (name, body) in [
            (
                ".codex/auth.json",
                r#"{"tokens":{"account_id":"account-private"}}"#,
            ),
            (
                ".claude.json",
                r#"{"oauthAccount":{"accountUuid":"account-private"}}"#,
            ),
        ] {
            let path = home.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        }
        let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
        command
            .args(["worker", "cron"])
            .arg(state)
            .arg(endpoint)
            .arg(self.credential(credential))
            .arg(repository)
            .arg(cli)
            .env("AC_OVERLORD", stand.base())
            .env_remove("AC_CRON_OWNER")
            .env_remove("AC_CRON_TASKS")
            .env_remove("AC_CRON_MEMBER")
            .env("AC_SLOTS", state.parent().unwrap().join("slots"))
            .env("AC_SLOT_COUNT", "2")
            .env("AC_WORKER_LOADAVG_FILE", "/nonexistent")
            .env("HOME", &home)
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .env_remove("CODEX_HOME")
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("AC_WORKER_AGENTS");
        command
    }
    pub(super) fn command(&self, key: &str, actor: &str, command: Value) -> Command {
        let path = self.directory.path().join(format!("{key}.json"));
        std::fs::write(&path, json!({"key":key,"command":command}).to_string()).unwrap();
        let mut process = Command::new(env!("CARGO_BIN_EXE_ac"));
        process
            .args(["workspace", "apply"])
            .arg(&self.endpoint)
            .arg(self.credential(actor))
            .arg(path)
            .env_remove("AC_CRON_OWNER")
            .env_remove("AC_CRON_TASKS")
            .env_remove("AC_CRON_MEMBER");
        process
    }
    pub(super) fn authorization(&self, actor: &str) -> String {
        let credential = std::fs::read_to_string(self.credential(actor)).unwrap();
        format!("Bearer {}", credential.trim())
    }

    fn submit(&self, key: &str, actor: &str, command: Value) -> Response<ureq::Body> {
        self.http
            .post(format!("{}/api/commands", self.endpoint))
            .header("Authorization", self.authorization(actor))
            .send_json(json!({"key": key, "command": command}))
            .unwrap()
    }
    pub(crate) fn get(
        &self,
        actor: &str,
        route: &str,
        headers: &[(&str, &str)],
    ) -> Response<ureq::Body> {
        let request = self.http.get(format!("{}/api/{route}", self.endpoint));
        let request = request.header("Authorization", self.authorization(actor));
        let sent = headers.iter().fold(request, |request, (name, value)| {
            request.header(*name, *value)
        });
        sent.call().unwrap()
    }
    pub(crate) fn read(&self, actor: &str, route: &str, headers: &[(&str, &str)]) -> Value {
        workspace_json(self.get(actor, route, headers), route)
    }
    pub(super) fn apply(&self, key: &str, actor: &str, command: Value) -> Value {
        workspace_json(self.submit(key, actor, command), key)
    }
    pub(super) fn open(&self) {
        self.apply("request","commander",json!({"operation":"open","title":"Recover browser intent","body":"  Original <script>alert(1)</script>\nKeep whitespace.  ","requirements":"A consumer can read the exact original after restart.","session":"worker-a","consumer":"commander"}));
        let source = self.show()["comments"][0]["source"].clone();
        for id in ["worker-a", "worker-b"] {
            self.apply(&format!("grant-{id}"),"commander",json!({"operation":"grant","session":id,"scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Fixture execution authority"}));
        }
    }
    pub(super) fn show(&self) -> Value {
        self.show_as("commander")
    }
    pub(super) fn show_as(&self, actor: &str) -> Value {
        self.show_in_view(actor, "full")
    }
    pub(super) fn show_in_view(&self, actor: &str, view: &str) -> Value {
        let response = current(|| self.get(actor, "state", &[("AC-View", view)]));
        workspace_json(response, actor)
    }
    pub(super) fn stored_proposal(&self, id: &str) -> Value {
        self.show()["wiki"]["proposals"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == id)
            .unwrap()
            .clone()
    }
    // Keep background writes out of comparisons between otherwise identical reads.
    pub(crate) fn hold_revision(&self) -> rusqlite::Connection {
        let journal = rusqlite::Connection::open(self.store.join("journal.sqlite3")).unwrap();
        journal.busy_timeout(Duration::from_secs(5)).unwrap();
        journal.execute_batch("BEGIN IMMEDIATE").unwrap();
        journal
    }

    pub(crate) fn read_message(&self, actor: &str, id: &str, body: &str) {
        let view = self.show();
        let row = found(&view, "comments", "id", id);
        assert_eq!(row["body"], body);
        self.apply(&format!("read-{id}"), actor, json!({"operation":"acknowledge","thread":row["thread"],"comment":id,"digest":row["source"]["snapshot"]}));
    }

    pub(crate) fn basis_for(&self, task: &str) -> serde_json::Value {
        let view = self.show();
        let thread = found(&view, "threads", "id", task);
        thread["basis"]["task"]["expected"].clone()
    }

    pub(crate) fn accepted(&self) {
        self.open();
        self.apply(
            "pickup",
            "worker-a",
            json!({"operation":"take","task":"ws-request-task","expected":self.basis()}),
        );
        self.apply("report", "worker-a", json!({"operation":"report","task":"ws-request-task","expected":self.basis(),"sortie":"ws-pickup","summary":"Recovered the original.","evidence":[{"reference":"fixture","observation":"Compared bytes after restart."}]}));
        self.apply("accepted", "commander", json!({"operation":"assess","task":"ws-request-task","expected":self.basis(),"report":"ws-report","verdict":"accept","summary":"Original recovered.","evidence":[{"reference":"fixture","observation":"Counterexample: Edited text replaces the original.\nRuled out by reading the preserved original."}]}));
    }

    pub(crate) fn proposal(&self, title: &str, previous: Option<&str>) -> Value {
        let mut basis = self.show()["threads"][0]["basis"].clone();
        basis["previous"] = json!(previous);
        json!({"operation":"propose","thread":"ws-request-task","basis":basis,"critique":{"required":0,"reason":"Routine fixture conclusion","exception":null},"title":title,"markdown":"The conclusion survives restart.\n\n<script>window.injected=true</script>\n\n[bad](javascript:alert(1))\n![remote](https://example.test/track)"})
    }

    pub(crate) fn publish(&self, proposal: &str) -> Value {
        json!({"operation":"publish","thread":"ws-request-task","proposal":proposal,"digest":self.show()["wiki"]["proposals"].as_array().unwrap().iter().find(|p|p["id"]==proposal).unwrap()["digest"]})
    }
    pub(super) fn basis(&self) -> Value {
        let v = self.show();
        let t = &v["journal"]["tasks"][0];
        json!({"mission_revision":1,"revision":t["state"]["revision"],"generation":t["state"]["generation"]})
    }
    pub(super) fn reject(&self, key: &str, actor: &str, command: Value) {
        self.expect_write_failure(key, actor, command, |status| status.is_client_error());
    }

    pub(super) fn interrupted(&self, key: &str, actor: &str, command: Value) {
        self.expect_write_failure(key, actor, command, |status| {
            status == StatusCode::SERVICE_UNAVAILABLE
        });
    }

    fn expect_write_failure(
        &self,
        key: &str,
        actor: &str,
        command: Value,
        accepts: impl FnOnce(StatusCode) -> bool,
    ) {
        self.unchanged(|| {
            let mut response = self.submit(key, actor, command);
            let status = response.status();
            assert!(
                accepts(status),
                "{key}: {status} {}",
                response.body_mut().read_to_string().unwrap()
            );
        });
    }

    pub(super) fn unchanged(&self, attempt: impl FnOnce()) {
        let before = self.show();
        attempt();
        let after = self.show();
        for field in ["tasks", "missions", "entries"] {
            assert_eq!(before["journal"][field], after["journal"][field]);
        }
        assert_eq!(before["comments"], after["comments"]);
        assert_eq!(before["threads"], after["threads"]);
    }
}

pub(super) fn found<'a>(view: &'a Value, list: &str, key: &str, id: &str) -> &'a Value {
    let rows = view[list].as_array().unwrap();
    rows.iter().find(|item| item[key] == id).unwrap()
}

pub(crate) fn amend(thread: &str, comment: &str, body: &str) -> Value {
    json!({"operation":"amend","thread":thread,"comment":comment,"body":body})
}

pub(crate) fn without_messages(mut pending: Value) -> Value {
    for row in pending.as_array_mut().into_iter().flatten() {
        if let Some(object) = row.as_object_mut() {
            object.remove("messages");
        }
    }
    pending
}

pub(crate) fn now() -> u64 {
    std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64
}

pub(crate) fn claude_typed(session: &str, uuid: &str, at: &str, text: &str) -> Value {
    json!({"isSidechain":false,"promptId":"00000000-0000-4000-8000-0000000000bb","type":"user","message":{"role":"user","content":text},"origin":{"kind":"human"},"turnOrigin":"human","uuid":uuid,"timestamp":at,"userType":"external","entrypoint":"cli","cwd":"/work/project","sessionId":session,"version":"2.1.337","gitBranch":"main"})
}

pub(crate) fn claude_answered(who: &str, id: &str, at: &str, stop: &str, body: &str) -> Value {
    json!({"parentUuid":"00000000-0000-4000-8000-0000000000aa","isSidechain":false,"type":"assistant","message":{"role":"assistant","stop_reason":stop,"content":[{"type":"text","text":body}]},"uuid":id,"timestamp":at,"sessionId":who})
}

pub(crate) fn claude_queued(session: &str, uuid: &str, at: &str, text: &str) -> Value {
    json!({"parentUuid":"00000000-0000-4000-8000-0000000000aa","isSidechain":false,"type":"attachment","attachment":{"type":"queued_command","commandMode":"prompt","prompt":text,"origin":{"kind":"human"}},"uuid":uuid,"timestamp":at,"sessionId":session})
}

pub(crate) fn claude_second(second: u8) -> String {
    format!("2026-12-08T00:00:{second:02}.000Z")
}

pub(crate) fn claude_spoken(later: i64) -> String {
    let db = rusqlite::Connection::open_in_memory().unwrap();
    let sql = "SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now',(?1/1000.0)||' seconds')";
    db.query_row(sql, [later], |row| row.get(0)).unwrap()
}

pub(crate) fn claude_log(path: &Path, rows: &[Value]) {
    let rows: String = rows.iter().map(|row| format!("{row}\n")).collect();
    std::fs::write(path, rows).unwrap();
}

pub(crate) fn import_claude(w: &Workspace, path: &Path) {
    success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["conversations", "import", "claude"])
            .arg(&w.store)
            .arg(path)
            .output()
            .unwrap(),
    );
}

pub(crate) fn import_claude_rows(w: &Workspace, path: &Path, rows: &[Value]) {
    claude_log(path, rows);
    import_claude(w, path);
}

pub(crate) fn import_claude_named(w: &Workspace, name: &str, rows: &[Value]) {
    import_claude_rows(w, &w.directory.path().join(name), rows);
}

fn workspace_json(mut response: ureq::http::Response<ureq::Body>, label: &str) -> Value {
    let status = response.status();
    let body = response.body_mut().read_to_string().unwrap();
    assert!(status.is_success(), "{label}: {status} {body}");
    serde_json::from_str(&body).unwrap()
}

#[test]
fn http_fixture_and_cli_observe_the_same_receipt_and_actor_state() {
    let workspace = Workspace::new();
    let command = json!({"operation":"discuss","target":{"kind":"main"},"body":"Fixture bootstrap","session":"worker-a"});
    let receipt = workspace.apply("bootstrap-parity", "commander", command.clone());
    assert_eq!(
        success(
            workspace
                .command("bootstrap-parity", "commander", command)
                .output()
                .unwrap()
        ),
        receipt
    );
    let invalid = json!({"operation":"comment","thread":"absent","body":"Not a real thread"});
    workspace.reject("fixture-rejected", "commander", invalid.clone());
    let cli = workspace
        .command("fixture-rejected", "commander", invalid)
        .output()
        .unwrap();
    assert_eq!(cli.status.code(), Some(2));
    for actor in ["commander", "worker-a", "worker-b"] {
        let cli = success(
            Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["workspace", "show", &workspace.endpoint])
                .arg(workspace.credential(actor))
                .output()
                .unwrap(),
        );
        let http = workspace.show_as(actor);
        for field in ["actor", "sessions", "comments", "threads", "grants"] {
            assert_eq!(cli[field], http[field], "{actor} {field}");
        }
        assert_eq!(http["actor"], actor);
    }
}

pub(super) fn current(
    mut read: impl FnMut() -> ureq::http::Response<ureq::Body>,
) -> ureq::http::Response<ureq::Body> {
    let started = std::time::Instant::now();
    loop {
        let response = read();
        if !response.headers().contains_key("ac-stale") {
            return response;
        }
        assert!(
            started.elapsed().as_secs() < 30,
            "the view stayed on an earlier build"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[test]
fn a_stopped_server_leaves_its_store_free_after_its_last_child_lets_go() {
    let mut w = Workspace::empty();
    std::fs::create_dir_all(&w.store).unwrap();
    let path = w.store.join("controller.lock");
    let child_copy = FileLock::wait(std::fs::File::create(&path).unwrap()).unwrap();
    w.server = Some(Command::new("sleep").arg("60").spawn().unwrap());
    let child = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        drop(child_copy);
    });
    w.stop();
    FileLock::attempt(std::fs::File::open(&path).unwrap()).unwrap();
    child.join().unwrap();
}

pub(crate) fn import_records(w: &Workspace, log: &Path, records: &[Value]) -> String {
    std::fs::write(
        log,
        records.iter().map(|r| format!("{r}\n")).collect::<String>(),
    )
    .unwrap();
    let result = success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["conversations", "import", "codex"])
            .arg(&w.store)
            .arg(log)
            .output()
            .unwrap(),
    );
    result[0]["snapshot"].as_str().unwrap().to_owned()
}

pub(crate) fn git(directory: &Path, args: &[&str]) -> String {
    let identity = [
        "-c",
        "user.name=F",
        "-c",
        concat!("user.email=f@", "example.test"),
    ];
    let output = Command::new("git")
        .arg("-C")
        .arg(directory)
        .args(identity)
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}
