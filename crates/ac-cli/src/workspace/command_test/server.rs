use ac_agents::file_lock::FileLock;
use serde_json::json;
use std::{
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::Duration,
};

pub(crate) struct Workspace {
    pub(crate) directory: tempfile::TempDir,
    pub(crate) store: PathBuf,
    pub(crate) endpoint: String,
    pub(crate) server: Option<Child>,
    pub(crate) no_resume: Option<FileLock>,
    pub(crate) http: ureq::Agent,
}

impl Drop for Workspace {
    fn drop(&mut self) {
        self.stop();
    }
}

pub(crate) fn login(user: &str) -> String {
    [user, "fixture.test"].join("@")
}

pub(crate) fn server_tools(root: &Path) -> PathBuf {
    let tools = root.join("server-tools");
    if !tools.exists() {
        std::fs::create_dir(&tools).unwrap();
        for name in [
            "sh",
            "git",
            "env",
            "cut",
            "sleep",
            "rm",
            "cat",
            "head",
            "mkdir",
            "mv",
            "date",
            #[cfg(target_os = "linux")]
            "flock",
        ] {
            let source = ["/usr/bin", "/bin"]
                .map(|dir| Path::new(dir).join(name))
                .into_iter()
                .find(|path| path.is_file())
                .unwrap();
            std::os::unix::fs::symlink(source, tools.join(name)).unwrap();
        }
    }
    tools
}

impl Workspace {
    pub(crate) fn empty() -> Self {
        let directory = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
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

    pub(crate) fn restart_with(&mut self, file: &str, value: &str) {
        self.stop();
        std::fs::write(self.directory.path().join(file), value).unwrap();
        self.start();
    }

    pub(crate) fn start(&mut self) {
        std::fs::create_dir_all(&self.store).unwrap();
        std::fs::write(self.store.join("report-commit-fixture"), "").unwrap();
        let root = self.directory.path();
        let assets = root.join("assets");
        std::fs::create_dir_all(&assets).unwrap();
        std::fs::write(assets.join("index.html"), "Fixture").unwrap();
        let mut server = Command::new(env!("CARGO_BIN_EXE_ac"));
        server.env_clear();
        let mut fixture_bin = None;
        if root.join("terminal-admission-enabled").exists() {
            server.env(
                "AC_TERMINAL_ADMISSION_FIXTURE",
                root.join("terminal-admission.sock"),
            );
        }
        server.env("AC_COMMANDER_LOGIN", login("commander"));
        server.env("AC_PASS_MILLIS", "250");
        // A board reads the controller's slot record; a fixture never reads the machine's
        // own, nor the slots a peer fixture keeps under `slots`. Seat fixtures set their own.
        server.env("AC_SLOTS", root.join("controller-slots"));
        if !root.join("root-proxy").exists() {
            use std::os::unix::fs::MetadataExt;
            let uid = std::fs::metadata(root).unwrap().uid();
            server.env("AC_IDENTITY_PROXY_UID", uid.to_string());
        }
        let overlord = std::fs::read_to_string(root.join("overlord"));
        server.env("AC_OVERLORD", overlord.unwrap_or_default());
        server.env("AC_OVERLORD_PAGE", "https://overlord.test");
        if let Ok(page) = std::fs::read_to_string(root.join("board-overlord-page")) {
            server.env("AC_BOARD_OVERLORD_PAGE", page.trim());
        }
        let hosted = root.join("repositories.json");
        if !hosted.exists() {
            let home = std::fs::canonicalize(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
            std::fs::write(&hosted, json!({"ac": home.unwrap()}).to_string()).unwrap();
        }
        server.env("AC_REPOSITORIES", &hosted);
        if let Ok(state) = std::fs::read_to_string(root.join("state-home")) {
            server.env("XDG_STATE_HOME", state.trim());
        }
        server.env("AC_WORKER_LOADAVG_FILE", root.join("loadavg"));
        self.no_resume = None;
        if !root.join("resume-enabled").exists() {
            let lock = std::fs::File::create(self.store.join("worker-resume.lock")).unwrap();
            self.no_resume = Some(FileLock::wait(lock).unwrap());
        } else {
            server.env("AC_SLOTS", root.join("slots"));
            server.env("AC_SLOT_COUNT", "5");
        }
        let wait = std::fs::read_to_string(root.join("view-wait"));
        server.env("AC_VIEW_WAIT_MS", wait.as_deref().unwrap_or("30000"));
        if let Ok(millis) = std::fs::read_to_string(root.join("full-check")) {
            server.env("AC_FULL_CHECK_MILLIS", millis);
        }
        let settings = root.join("builtin-landing");
        if let Ok(changed) = std::fs::read_to_string(&settings) {
            server.env("AC_SETTINGS", settings);
            server.env("AC_LANDING_PROVIDER", "builtin:github");
            server.env("AC_LANDING_GITHUB_REPO", "spilist/agent-company");
            server.env("AC_LANDING_GITHUB_SLUG", "ac");
            server.env("AC_LANDING_GITHUB_CHECKOUT", root.join("builtin-checkout"));
            server.env("AC_LANDING_MANAGED_INSTALL", "1");
            server.envs(changed.lines().filter_map(|line| line.split_once('=')));
            server.env("AC_LANDING_SYSTEMD_RUN", root.join("fake-systemd-run"));
            server.env("AC_LANDING_SYSTEMCTL", root.join("unit-status"));
            server.env("AC_STORE", &self.store);
            server.env("AC_SLOTS", root.join("builtin-slots"));
            server.env("AC_SLOT_COUNT", "5");
            server.env("GIT_CONFIG_GLOBAL", "/dev/null");
            server.env("SERIAL_FIXTURE", root);
            self.arrival_fixture(&mut server);
            server.env_remove("AC_LANDING_LANES");
            if !root.join("lanes").exists() {
                server.env("AC_LANDING_LANES", "1");
            }
            fixture_bin = Some(root.join("builtin-bin"));
        }
        // Any fixture with a daemon can now survey worker configuration at startup.
        server.env("HOME", root);
        if let Ok(base) = std::fs::read_to_string(root.join("tailscale-api")) {
            server.env("AC_TAILSCALE_API", base.trim());
        }
        server.env("CODEX_HOME", root.join("codex-home"));
        if root.join("discovery").exists() {
            server.env_remove("AC_WORKER_AGENTS");
            fixture_bin = Some(root.join("bin"));
        } else if root.join("agents.json").exists() {
            server.env("AC_WORKER_AGENTS", root.join("agents.json"));
            let bin = root.join(if root.join("builtin-landing").exists() {
                "builtin-bin"
            } else {
                "bin"
            });
            std::fs::create_dir_all(&bin).unwrap();
            if !bin.join("codex").exists() {
                crate::fixture::executable::install("/usr/bin/false", &bin.join("codex"));
            }
            fixture_bin = Some(bin);
        } else {
            server.env_remove("AC_WORKER_AGENTS");
        }
        if root.join("codex-profile").exists() {
            server.env("AC_WORKER_PROFILE_CODEX", "og");
            server.env("SHELL", "/bin/sh");
            fixture_bin = None;
        }
        let path = fixture_bin.into_iter().chain([server_tools(root)]);
        server.env("PATH", std::env::join_paths(path).unwrap());
        server.env("XDG_RUNTIME_DIR", root.join("run"));
        let search = server
            .get_envs()
            .find(|(key, _)| *key == "PATH")
            .and_then(|(_, value)| value)
            .unwrap();
        assert!(std::env::split_paths(search).all(|dir| dir.starts_with(root)));
        let log = root.join("server.stderr");
        let mut child = server
            .args(["workspace", "serve"])
            .arg(&self.store)
            .arg(&assets)
            .args(["127.0.0.1:0", "https://workspace.test"])
            .arg("--exit-on-stdin-close")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(std::fs::File::create(&log).unwrap())
            .spawn()
            .unwrap();
        let (sender, lines) = mpsc::channel();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        std::thread::spawn(move || {
            for line in stdout.lines().map_while(std::result::Result::ok) {
                let _ = sender.send(line);
            }
        });
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let mut reason = "timed out waiting for readiness";
        while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
            let line = match lines.recv_timeout(left) {
                Ok(line) => line,
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    reason = "stdout closed before readiness";
                    break;
                }
            };
            let Some(ready) = line.strip_prefix("Workspace listening on ") else {
                continue;
            };
            let Some(port) = ready
                .strip_prefix("127.0.0.1:")
                .and_then(|s| {
                    s.strip_suffix(" at /agent-company; browser origin https://workspace.test")
                })
                .and_then(|s| s.parse::<std::num::NonZeroU16>().ok())
            else {
                reason = "invalid readiness announcement";
                break;
            };
            self.endpoint = format!("http://127.0.0.1:{port}/agent-company");
            self.server = Some(child);
            let db = rusqlite::Connection::open(self.store.join("journal.sqlite3")).unwrap();
            db.execute_batch("INSERT OR IGNORE INTO workspace_settings(key,value) VALUES
                ('seat_loop_model/opencode/opencode/custom-free',1),('seat_loop_model/opencode/opencode-go/custom',2)").unwrap();
            return;
        }
        let _ = child.kill();
        let status = child.wait().unwrap();
        panic!(
            "Server did not start ({reason}, {status}): {}",
            String::from_utf8_lossy(&std::fs::read(log).unwrap())
        );
    }

    fn arrival_fixture(&self, server: &mut Command) {
        for (name, _) in std::env::vars_os() {
            if name.as_encoded_bytes().starts_with(b"AC_LANDING_ARRIVAL_") {
                server.env_remove(name);
            }
        }
        let root = self.directory.path();
        let adapter = root.join("builtin-bin/arrival");
        let mode = std::fs::read_to_string(root.join("arrival-fixture")).unwrap_or_default();
        match mode.as_str() {
            "none" => return,
            "empty" => server.env("AC_LANDING_ARRIVAL_CLAUDE", ""),
            "relative" => server.env("AC_LANDING_ARRIVAL_CLAUDE", "invalid"),
            "typo" => server.env("AC_LANDING_ARRIVAL_CLAUDE_BAD", &adapter),
            "author" => server.env("AC_LANDING_ARRIVAL_CODEX", &adapter),
            "" => server
                .env("AC_LANDING_ARRIVAL_CLAUDE", &adapter)
                .env("AC_LANDING_ARRIVAL_OPENCODE", &adapter),
            _ => panic!("unexpected arrival fixture"),
        };
    }

    pub(crate) fn stop(&mut self) {
        if let Some(mut child) = self.server.take() {
            child.kill().unwrap();
            child.wait().unwrap();
            if let Err(error) = self.await_lock_kept_by_unexecuted_children()
                && !std::thread::panicking()
            {
                panic!("Controller lock unavailable after stop: {error}");
            }
        }
    }

    fn await_lock_kept_by_unexecuted_children(&self) -> std::io::Result<()> {
        let lock = match std::fs::File::open(self.store.join("controller.lock")) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        let start = std::time::Instant::now();
        loop {
            match FileLock::attempt(lock.try_clone()?) {
                Ok(_) => return Ok(()),
                Err(std::fs::TryLockError::WouldBlock)
                    if start.elapsed() < Duration::from_secs(10) =>
                {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(error) => return Err(error.into()),
            }
        }
    }
}
