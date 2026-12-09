use super::Workspace;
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
            let repository = std::fs::read_to_string(self.directory.path().join("repository"));
            server.env("AC_REPOSITORY", repository.unwrap_or_default());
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
fn the_named_repository_lists_its_documents_and_a_missing_one_stops_the_server() {
    let mut w = Workspace::empty();
    let checkout = w.directory.path().join("checkout");
    std::fs::create_dir_all(checkout.join("docs")).unwrap();
    std::fs::write(checkout.join("docs/Kept.md"), "What is kept.\n").unwrap();
    let checkout = checkout.canonicalize().unwrap();
    std::fs::write(
        w.directory.path().join("repository"),
        checkout.to_str().unwrap(),
    )
    .unwrap();
    w.start();
    let key = std::fs::read_to_string(w.credential("commander")).unwrap();
    let view: serde_json::Value = ureq::get(format!("{}/api/state", w.endpoint))
        .header("authorization", format!("Bearer {}", key.trim()))
        .call()
        .unwrap()
        .body_mut()
        .read_json()
        .unwrap();
    assert_eq!(view["repository"], checkout.to_str().unwrap());
    let kept = checkout.join("docs/Kept.md");
    assert!(
        view["links"]
            .as_array()
            .unwrap()
            .iter()
            .any(|link| link["path"] == kept.to_str().unwrap() && link["text"] == "What is kept."),
        "{}",
        view["links"]
    );
    let assets = w.directory.path().join("assets");
    let refused = Command::new(env!("CARGO_BIN_EXE_ac"))
        .env("AC_REPOSITORY", w.directory.path().join("absent"))
        .args(["workspace", "serve"])
        .arg(&w.store)
        .arg(&assets)
        .args(["127.0.0.1:0", "http://127.0.0.1"])
        .output()
        .unwrap();
    assert!(!refused.status.success());
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("AC_REPOSITORY must name a checkout"),
        "{refused:?}"
    );
}
