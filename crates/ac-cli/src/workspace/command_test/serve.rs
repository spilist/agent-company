use super::Workspace;
use serde_json::json;
use std::{
    io::{BufRead, BufReader},
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};
impl Workspace {
    pub(super) fn install_repository(&self) -> Vec<String> {
        let root = self.directory.path().join("install-repository");
        std::fs::create_dir(&root).unwrap();
        let git = |args: &[&str]| {
            let output = Command::new("git")
                .args(args)
                .current_dir(&root)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            String::from_utf8(output.stdout).unwrap()
        };
        git(&["init", "--quiet"]);
        git(&["config", "user.name", "Rule fixture"]);
        git(&["config", "user.email", "rule-fixture"]);
        git(&["commit", "--quiet", "--allow-empty", "-m", "Base"]);
        let mut heads = Vec::new();
        for message in ["First installation", "Second installation"] {
            git(&["commit", "--quiet", "--allow-empty", "-m", message]);
            heads.push(git(&["rev-parse", "HEAD"]).trim().to_owned());
        }
        std::fs::write(
            self.directory.path().join("repositories.json"),
            json!({"ac": root}).to_string(),
        )
        .unwrap();
        heads
    }

    // Keep background writes out of comparisons between otherwise identical reads.
    pub(super) fn hold_revision(&self) -> rusqlite::Connection {
        let journal = rusqlite::Connection::open(self.store.join("journal.sqlite3")).unwrap();
        journal.busy_timeout(Duration::from_secs(5)).unwrap();
        journal.execute_batch("BEGIN IMMEDIATE").unwrap();
        journal
    }
    pub(super) fn read_message(&self, actor: &str, id: &str, body: &str) {
        let view = self.show();
        let row = view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap();
        assert_eq!(row["body"], body);
        self.apply(&format!("read-{id}"), actor, json!({"operation":"acknowledge","thread":row["thread"],"comment":id,"digest":row["source"]["snapshot"]}));
    }
    pub(super) fn basis_for(&self, task: &str) -> serde_json::Value {
        let view = self.show();
        view["threads"]
            .as_array()
            .unwrap()
            .iter()
            .find(|thread| thread["id"] == task)
            .unwrap()["basis"]["task"]["expected"]
            .clone()
    }
    pub(super) fn start(&mut self) {
        std::fs::create_dir_all(&self.store).unwrap();
        std::fs::write(self.store.join("report-commit-fixture"), "").unwrap();
        let assets = self.directory.path().join("assets");
        std::fs::create_dir_all(&assets).unwrap();
        std::fs::write(assets.join("index.html"), "Fixture").unwrap();
        let mut server = Command::new(env!("CARGO_BIN_EXE_ac"));
        server.env("AC_COMMANDER_LOGIN", super::identity::login("commander"));
        // A board reads the controller's slot record; a fixture never reads the machine's
        // own, nor the slots a peer fixture keeps under `slots`. Seat fixtures set their own.
        server.env("AC_SLOTS", self.directory.path().join("controller-slots"));
        if !self.directory.path().join("root-proxy").exists() {
            use std::os::unix::fs::MetadataExt;
            let uid = std::fs::metadata(self.directory.path()).unwrap().uid();
            server.env("AC_IDENTITY_PROXY_UID", uid.to_string());
        }
        let overlord = std::fs::read_to_string(self.directory.path().join("overlord"));
        server.env("AC_OVERLORD", overlord.unwrap_or_default());
        server.env("AC_OVERLORD_PAGE", "https://overlord.test");
        let hosted = self.directory.path().join("repositories.json");
        if !hosted.exists() {
            let home = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let home = home.canonicalize().unwrap();
            std::fs::write(&hosted, json!({"ac": home}).to_string()).unwrap();
        }
        server.env("AC_REPOSITORIES", &hosted);
        if let Ok(state) = std::fs::read_to_string(self.directory.path().join("state-home")) {
            server.env("XDG_STATE_HOME", state.trim());
        }
        server.env(
            "AC_WORKER_LOADAVG_FILE",
            self.directory.path().join("loadavg"),
        );
        if self.directory.path().join("resume-enabled").exists() {
            server.env("AC_WORKER_RESUME_KEY", self.credential("z-main"));
            server.env("AC_WORKER_RESUME_TARGET", "%1");
            server.env("AC_SLOTS", self.directory.path().join("slots"));
            server.env("AC_SLOT_COUNT", "5");
        }
        if self.directory.path().join("seat-enabled").exists() {
            let missing = std::fs::read_to_string(self.directory.path().join("seat-missing"))
                .unwrap_or_default();
            if missing != "key" {
                let key = self.directory.path().join("seat.key");
                server.env(
                    "AC_SEAT_KEY",
                    if key.exists() {
                        key
                    } else {
                        self.credential("z-main")
                    },
                );
            }
            if self.directory.path().join("seat-target-bad").exists() {
                server.env("AC_SEAT_TARGET", "bad");
            } else {
                server.env(
                    "AC_SEAT_TARGET",
                    if missing == "target" { "" } else { "%1" },
                );
            }
            server.env("AC_SLOTS", self.directory.path().join("slots"));
            server.env("AC_SLOT_COUNT", "5");
        }
        if let Ok(seconds) = std::fs::read_to_string(self.directory.path().join("stats-refresh")) {
            server.env("AC_STATS_REFRESH_SECONDS", seconds.trim());
        }
        if self.directory.path().join("login-fast").exists() {
            server.env("AC_LOGIN_TICK_SECONDS", "1");
        }
        if self.directory.path().join("repair-provider").exists() {
            server.env(
                "AC_LANDING_PROVIDER",
                self.directory.path().join("repair-provider"),
            );
            server.env("AC_LANDING_KEY", self.credential("z-main"));
        }
        if self.directory.path().join("landing-enabled").exists() {
            server.env(
                "AC_LANDING_PROVIDER",
                self.directory.path().join("landing-provider"),
            );
            server.env("AC_LANDING_KEY", self.credential("worker-b"));
        }
        if self.directory.path().join("builtin-landing").exists() {
            let root = self.directory.path();
            server.env("AC_LANDING_PROVIDER", "builtin:github");
            server.env("AC_LANDING_KEY", self.credential("worker-b"));
            server.env("AC_LANDING_GITHUB_REPO", "owner/repo");
            server.env("AC_LANDING_GITHUB_SLUG", "ac");
            server.env("AC_LANDING_GITHUB_CHECKOUT", root.join("builtin-checkout"));
            server.env("AC_LANDING_GITHUB_GH", root.join("builtin-bin/gh"));
            server.env("AC_LANDING_GITHUB_GIT", root.join("builtin-bin/git"));
            server.env("AC_LANDING_MANAGED_INSTALL", "1");
            server.env("AC_LANDING_REVIEW_CMD", root.join("builtin-bin/reviewer"));
            server.env("AC_LANDING_SYSTEMD_RUN", root.join("fake-systemd-run"));
            server.env("AC_LANDING_SYSTEMCTL", root.join("unit-status"));
            server.env("AC_STORE", &self.store);
            server.env("AC_SLOTS", root.join("builtin-slots"));
            server.env("AC_SLOT_COUNT", "5");
            server.env("GIT_CONFIG_GLOBAL", "/dev/null");
            if root.join("serial-queue").exists() {
                server.env("AC_LANDING_GITHUB_REPO", "spilist/agent-company");
                server.env_remove("AC_LANDING_REVIEW_CMD");
                server.env("SERIAL_FIXTURE", root);
                self.arrival_fixture(&mut server);
                if root.join("queue-handoff").exists() {
                    server.env("AC_LANDING_KEY", self.credential("worker-a"));
                }
            }
            if root.join("builtin-delayed").exists() {
                server.env("AC_LANDING_PROVIDER_SECONDS", "1");
            }
            server.env(
                "PATH",
                format!(
                    "{}:{}",
                    root.join("builtin-bin").display(),
                    std::env::var("PATH").unwrap_or_default()
                ),
            );
            if root.join("builtin-resume").exists() {
                server.env("AC_WORKER_RESUME_KEY", self.credential("worker-b"));
                server.env("AC_WORKER_RESUME_TARGET", "%1");
            }
        }
        if self.directory.path().join("managed-landing").exists() {
            server.env(
                "AC_SETTINGS",
                self.directory.path().join("nondefault-settings.env"),
            );
            server.env("AC_LANDING_MANAGED_INSTALL", "1");
            server.env(
                "AC_LANDING_SYSTEMD_RUN",
                self.directory.path().join("fake-systemd-run"),
            );
            server.env(
                "AC_LANDING_SYSTEMCTL",
                self.directory.path().join("unit-status"),
            );
            server.env("AC_STORE", &self.store);
            let path = format!(
                "{}:{}",
                self.directory.path().join("bin").display(),
                std::env::var("PATH").unwrap_or_default()
            );
            server.env("PATH", path);
        }
        let root = self.directory.path();
        // Any fixture with a daemon can now survey worker configuration at startup.
        server.env("HOME", root);
        if let Ok(base) = std::fs::read_to_string(root.join("tailscale-api")) {
            server.env("AC_TAILSCALE_API", base.trim());
        }
        server.env("CODEX_HOME", root.join("codex-home"));
        server.env("AC_WORKER_AGENTS", root.join("agents.json"));
        if root.join("discovery").exists() {
            server.env_remove("AC_WORKER_AGENTS");
            server.env("AC_WORKER_MODEL_OPENCODE", "opencode-go/custom");
            server.env("AC_WORKER_FREE_MODEL_OPENCODE", "opencode/custom-free");
            server.env(
                "PATH",
                format!("{}:/usr/bin:/bin", root.join("bin").display()),
            );
        } else if root.join("agents.json").exists() {
            use std::os::unix::fs::PermissionsExt;
            let bin = root.join(if root.join("builtin-landing").exists() {
                "builtin-bin"
            } else {
                "bin"
            });
            std::fs::create_dir_all(&bin).unwrap();
            if !bin.join("codex").exists() {
                std::fs::write(bin.join("codex"), "#!/bin/sh\nexit 1\n").unwrap();
                std::fs::set_permissions(bin.join("codex"), PermissionsExt::from_mode(0o755))
                    .unwrap();
            }
            server.env("PATH", format!("{}:/usr/bin:/bin", bin.display()));
        }
        if root.join("codex-profile").exists() {
            server.env("AC_WORKER_PROFILE_CODEX", "og");
            server.env("SHELL", "/bin/sh");
            server.env("PATH", "/usr/bin:/bin");
        }
        server.env("XDG_RUNTIME_DIR", self.directory.path().join("run"));
        let log = self.directory.path().join("server.stderr");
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
            return;
        }
        let _ = child.kill();
        let status = child.wait().unwrap();
        panic!(
            "Server did not start ({reason}, {status}): {}",
            String::from_utf8_lossy(&std::fs::read(log).unwrap())
        );
    }
}

#[cfg(test)]
#[path = "serve/tests.rs"]
mod tests;
#[path = "web_boundary.rs"]
mod web_boundary;
