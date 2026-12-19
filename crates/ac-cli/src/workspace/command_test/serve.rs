use super::Workspace;
use serde_json::json;
use std::{
    io::{BufRead, BufReader},
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};

impl Workspace {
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

#[test]
fn each_repository_lists_its_documents_from_the_checkout_this_machine_maps_it_to() {
    let mut w = Workspace::empty();
    let (kept, other) = (
        w.directory.path().join("kept"),
        w.directory.path().join("other"),
    );
    std::fs::create_dir_all(kept.join("docs")).unwrap();
    std::fs::write(kept.join("docs/Kept.md"), "What is kept.\n").unwrap();
    std::fs::write(
        kept.join("docs/Areas.yaml"),
        "areas:\n  - id: first\n    name: First area\n",
    )
    .unwrap();
    std::fs::create_dir_all(other.join("docs")).unwrap();
    std::fs::write(other.join("docs/Other.md"), "What the other keeps.\n").unwrap();
    let kept = kept.canonicalize().unwrap();
    let absent = w.directory.path().join("absent");
    std::fs::write(
        w.directory.path().join("repositories.json"),
        json!({"ac": kept, "overlord": other, "gone": absent}).to_string(),
    )
    .unwrap();
    w.start();
    for (slug, remote) in [("overlord", Some("git@example.test:o.git")), ("gone", None)] {
        w.apply(
            &format!("repository-{slug}"),
            "commander",
            json!({"operation":"repository","slug":slug,"remote":remote,"reason":"Fixture repository"}),
        );
    }
    let view = w.show();
    let seen: Vec<_> = view["repositories"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["slug"].as_str().unwrap(),
                r["checkout"].as_bool().unwrap(),
                r["areas"].as_array().unwrap().len(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [("ac", true, 1), ("overlord", true, 0), ("gone", false, 0)]
    );
    let links = view["links"].as_array().unwrap();
    let document = |repository: &str, title: &str| {
        links.iter().any(|link| {
            link["repository"] == repository
                && link["title"] == title
                && link["group"] == "Documents"
        })
    };
    assert!(
        document("ac", "Kept") && document("overlord", "Other"),
        "{links:?}"
    );
    assert!(
        !links.iter().any(|link| link["repository"] == "gone"),
        "{links:?}"
    );
    let keys: Vec<_> = view["boards"]["list"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["area:ac:first", "other"]);
}

#[test]
fn terminal_sidebar_rejects_worker_credentials() {
    let w = Workspace::new();
    let key = std::fs::read_to_string(w.credential("worker-a")).unwrap();
    let response = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .new_agent()
        .get(format!("{}/api/sidebar", w.endpoint))
        .header("Authorization", format!("Bearer {key}"))
        .call()
        .unwrap();
    assert_eq!(response.status().as_u16(), 403);
}

#[cfg(target_os = "linux")]
#[test]
fn repository_files_refuse_workers_hidden_paths_and_symlink_escapes() {
    use std::os::unix::fs::symlink;
    let mut w = Workspace::empty();
    let checkout = w.directory.path().join("checkout");
    let outside = w.directory.path().join("outside");
    std::fs::create_dir_all(checkout.join("docs")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(checkout.join("docs/public.txt"), "public").unwrap();
    std::fs::write(
        checkout.join("docs/readme.md"),
        "# Hello\n<script>alert(1)</script>",
    )
    .unwrap();
    std::fs::write(checkout.join("docs/image.png"), b"\x89PNG\r\n\x1a\nfixture").unwrap();
    std::fs::write(checkout.join(".secret"), "hidden").unwrap();
    std::fs::write(outside.join("secret.txt"), "outside").unwrap();
    symlink(&outside, checkout.join("escape")).unwrap();
    symlink(outside.join("secret.txt"), checkout.join("link.txt")).unwrap();
    std::fs::write(
        w.directory.path().join("repositories.json"),
        json!({"ac": &checkout}).to_string(),
    )
    .unwrap();
    w.start();
    w.apply("worker-a", "commander", json!({"operation":"register","session":"worker-a","engine":"codex","provider_session":"fixture-worker-a","label":"worker-a"}));
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg("worker-a")
            .stdout(Stdio::null())
            .status()
            .unwrap()
            .success()
    );
    let agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .new_agent();
    let request = |key: &str, path: &str| {
        agent
            .get(format!("{}/api/{path}", w.endpoint))
            .header(
                "Authorization",
                format!(
                    "Bearer {}",
                    std::fs::read_to_string(w.credential(key)).unwrap()
                ),
            )
            .call()
            .unwrap()
    };
    assert_eq!(
        request("worker-a", "repo-files?repo=ac").status().as_u16(),
        403
    );
    let listing: serde_json::Value = request("commander", "repo-files?repo=ac")
        .body_mut()
        .read_json()
        .unwrap();
    let entries = listing["entries"].as_array().unwrap();
    assert!(entries.iter().any(|entry| entry["name"] == "docs"));
    assert!(
        !entries
            .iter()
            .any(|entry| [".secret", "escape", "link.txt"]
                .contains(&entry["name"].as_str().unwrap()))
    );
    let search: serde_json::Value = request("commander", "repo-files?repo=ac&q=public")
        .body_mut()
        .read_json()
        .unwrap();
    assert_eq!(search["entries"][0]["path"], "docs/public.txt");
    let markdown: serde_json::Value =
        request("commander", "repo-file?repo=ac&path=docs%2Freadme.md")
            .body_mut()
            .read_json()
            .unwrap();
    assert!(
        markdown["html"]
            .as_str()
            .unwrap()
            .contains("<h1>Hello</h1>")
    );
    assert!(!markdown["html"].as_str().unwrap().contains("<script>"));
    let image: serde_json::Value = request("commander", "repo-file?repo=ac&path=docs%2Fimage.png")
        .body_mut()
        .read_json()
        .unwrap();
    assert_eq!(image["mime"], "image/png");
    let content: serde_json::Value =
        request("commander", "repo-file?repo=ac&path=docs%2Fpublic.txt")
            .body_mut()
            .read_json()
            .unwrap();
    assert_eq!(content["text"], "public");
    for path in [
        ".secret",
        "..%2Foutside%2Fsecret.txt",
        "escape%2Fsecret.txt",
        "link.txt",
    ] {
        assert_ne!(
            request("commander", &format!("repo-file?repo=ac&path={path}"))
                .status()
                .as_u16(),
            200,
            "{path}"
        );
    }
    std::fs::rename(&checkout, w.directory.path().join("displaced")).unwrap();
    symlink(&outside, &checkout).unwrap();
    assert_ne!(
        request("commander", "repo-file?repo=ac&path=secret.txt")
            .status()
            .as_u16(),
        200
    );
    assert_ne!(
        request("commander", "repo-files?repo=unregistered")
            .status()
            .as_u16(),
        200
    );
}

#[test]
fn http_authority_origin_and_static_path_boundaries() {
    let w = Workspace::new();
    let key = std::fs::read_to_string(w.credential("commander")).unwrap();
    assert_eq!(key.trim().len(), 64);
    let authorization = format!("Bearer {}", key.trim());
    let http = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .new_agent();
    let url = |route: &str| format!("{}{route}", w.endpoint);
    assert_eq!(
        http.get(url("/api/state"))
            .call()
            .unwrap()
            .status()
            .as_u16(),
        401
    );
    assert_eq!(
        http.get(url("/api/state"))
            .header("Authorization", &authorization)
            .call()
            .unwrap()
            .status()
            .as_u16(),
        200
    );
    let data = json!({"key":"external", "command":{"operation":"register", "session":"external", "engine":"codex", "provider_session":"x", "label":"x"}});
    let post = |origin: Option<&str>, data: &serde_json::Value| {
        let request = http
            .post(url("/api/commands"))
            .header("Authorization", &authorization);
        let request = if let Some(origin) = origin {
            request.header("Origin", origin)
        } else {
            request
        };
        request.send_json(data).unwrap().status().as_u16()
    };
    assert_eq!(post(Some("https://foreign.test"), &data), 403);
    assert_eq!(post(None, &data), 200);
    assert_eq!(post(Some("https://workspace.test"), &data), 200);
    let mut named = data;
    named["actor"] = json!("controller");
    assert_eq!(post(Some("https://workspace.test"), &named), 422);
    for route in ["/commander.key", "/../../journal.sqlite3"] {
        assert_eq!(
            http.get(url(route)).call().unwrap().status().as_u16(),
            404,
            "{route}"
        );
    }
    assert_eq!(w.show()["sessions"].as_array().unwrap().len(), 3);
}
