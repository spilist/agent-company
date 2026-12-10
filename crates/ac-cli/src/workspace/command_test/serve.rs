use super::Workspace;
use serde_json::json;
use std::{
    io::{BufRead, BufReader},
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};

impl Workspace {
    pub(super) fn start(&mut self) {
        static START: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _start = START.lock().unwrap();
        let assets = self.directory.path().join("assets");
        std::fs::create_dir_all(&assets).unwrap();
        std::fs::write(assets.join("index.html"), "Fixture").unwrap();
        for _ in 0..20 {
            let bound = std::net::TcpListener::bind("127.0.0.1:0");
            let address = bound.unwrap().local_addr().unwrap();
            self.endpoint = format!("http://{address}/agent-company");
            let mut server = Command::new(env!("CARGO_BIN_EXE_ac"));
            server.env("AC_COMMANDER_LOGIN", "commander@fixture.test");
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
            server.env("XDG_RUNTIME_DIR", self.directory.path().join("run"));
            let mut child = server
                .args(["workspace", "serve"])
                .arg(&self.store)
                .arg(&assets)
                .arg(address.to_string())
                .arg(format!("http://{address}"))
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            let (sender, lines) = mpsc::channel();
            let stdout = BufReader::new(child.stdout.take().unwrap());
            std::thread::spawn(move || {
                for line in stdout.lines().map_while(std::result::Result::ok) {
                    let _ = sender.send(line);
                }
            });
            loop {
                match lines.recv_timeout(Duration::from_secs(10)) {
                    Ok(line) if line.starts_with("Workspace listening on ") => {
                        self.server = Some(child);
                        return;
                    }
                    Ok(_) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        child.kill().unwrap();
                        panic!("Server did not start: {:?}", child.wait_with_output());
                    }
                }
            }
            let output = child.wait_with_output().unwrap();
            let error = String::from_utf8_lossy(&output.stderr);
            assert!(error.contains("Address already in use"), "{error}");
        }
        panic!("Server found no free port");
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
