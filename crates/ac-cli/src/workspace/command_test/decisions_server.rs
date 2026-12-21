use std::{path::Path, process::Command};

const CHILD: &str = "serve::decisions_server::fixture_server";
const RECEIVER: &str = "AC_FIXTURE_DECISIONS_RECEIVER";
const SERVE: &str = "AC_FIXTURE_SERVE_ARGS";

fn receiver(root: &Path) -> bool {
    root.join("decisions-url").exists()
}

pub(super) fn command(root: &Path) -> Command {
    if !receiver(root) {
        return Command::new(env!("CARGO_BIN_EXE_ac"));
    }
    for marker in [
        "builtin-landing",
        "resume-enabled",
        "seat-enabled",
        "managed-landing",
    ] {
        assert!(!root.join(marker).exists(), "{marker} needs the shipped ac");
    }
    let mut harness = Command::new(std::env::current_exe().unwrap());
    harness.args(["--ignored", "--exact", "--nocapture", "-q", CHILD]);
    harness
}

pub(super) fn configure(server: &mut Command, root: &Path) {
    assert!(
        !(receiver(root) && root.join("decisions-env-url").exists()),
        "a fixture either installs a receiver or proves the shipped binary ignores one"
    );
    if let Ok(url) = std::fs::read_to_string(root.join("decisions-url")) {
        server.env(RECEIVER, url.trim());
    }
    if let Ok(url) = std::fs::read_to_string(root.join("decisions-env-url")) {
        server.env("AC_DECISIONS_TEST_ENDPOINT", url.trim());
        server.env(RECEIVER, url.trim());
    }
    if let Ok(proxy) = std::fs::read_to_string(root.join("decisions-proxy")) {
        server.env("HTTPS_PROXY", proxy.trim());
        server.env("NO_PROXY", "127.0.0.1");
    }
}

pub(super) fn serve(server: &mut Command, root: &Path, store: &Path, assets: &Path) {
    let args = [
        "serve",
        store.to_str().unwrap(),
        assets.to_str().unwrap(),
        "127.0.0.1:0",
        "https://workspace.test",
        "--exit-on-stdin-close",
    ];
    if receiver(root) {
        server.env(SERVE, serde_json::to_string(&args).unwrap());
    } else {
        server.arg("workspace").args(args);
    }
}

#[test]
#[ignore = "started by Workspace::start as the server of a fixture with a Decisions receiver"]
fn fixture_server() {
    let (Ok(receiver), Ok(args)) = (std::env::var(RECEIVER), std::env::var(SERVE)) else {
        return;
    };
    ac_cli::decisions::fixture_endpoint(&receiver).unwrap();
    let args: Vec<String> = serde_json::from_str(&args).unwrap();
    ac_cli::workspace::run(&args).unwrap();
}
