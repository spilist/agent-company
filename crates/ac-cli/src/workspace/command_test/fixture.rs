#[path = "../../testing/executable.rs"]
pub mod executable;

use super::{Workspace, delivery::Overlord, success};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};
use ureq::http::{Response, StatusCode};

impl Workspace {
    pub(super) fn empty() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let store = directory.path().join("store");
        Self {
            directory,
            store,
            endpoint: String::new(),
            server: None,
            no_resume: None,
            http: ureq::Agent::config_builder()
                .max_redirects(0)
                .http_status_as_error(false)
                .timeout_global(Some(Duration::from_secs(30)))
                .build()
                .new_agent(),
        }
    }
    pub(super) fn new() -> Self {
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
    pub(super) fn stop(&mut self) {
        if let Some(mut child) = self.server.take() {
            child.kill().unwrap();
            child.wait().unwrap();
            self.await_lock_kept_by_unexecuted_children();
        }
    }
    fn await_lock_kept_by_unexecuted_children(&self) {
        let lock = self.store.join("controller.lock");
        if lock.exists() {
            let _ = Command::new("flock")
                .args(["--wait", "10"])
                .arg(lock)
                .arg("true")
                .status();
        }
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
            .arg(path);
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
        let response = current(|| {
            self.http
                .get(format!("{}/api/state", self.endpoint))
                .header("Authorization", self.authorization(actor))
                .header("AC-View", view)
                .call()
                .unwrap()
        });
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

pub(crate) fn expected(w: &Workspace, task: &str) -> Value {
    w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task)
        .unwrap()["basis"]["task"]["expected"]
        .clone()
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
    let child_copy = std::fs::File::create(&path).unwrap();
    child_copy.lock().unwrap();
    w.server = Some(Command::new("sleep").arg("60").spawn().unwrap());
    let child = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        drop(child_copy);
    });
    w.stop();
    std::fs::File::open(&path).unwrap().try_lock().unwrap();
    child.join().unwrap();
}
