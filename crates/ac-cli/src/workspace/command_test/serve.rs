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
