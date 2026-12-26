use super::Workspace;
use super::delivery::worker::{AGENT, STARTER};
use super::delivery::{Overlord, pane, until};
use super::seat_loop;
use serde_json::{Value, json};
use std::{path::Path, process::Command};

const TASK: &str = "ws-request-task";

#[path = "seat_discovery.rs"]
pub(crate) mod discovery;

#[path = "go_profiles.rs"]
mod go_profiles;

#[path = "codex_profile.rs"]
mod codex_profile;

#[path = "codex_paths.rs"]
mod codex_paths;

fn worker_start(root: &Path, w: &Workspace, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command
        .args(["worker", "start"])
        .arg(&w.store)
        .arg(&w.endpoint)
        .arg(w.credential(STARTER))
        .args(args)
        .env_clear()
        .env("HOME", root)
        .env(
            "PATH",
            format!(
                "{}:{}:{}",
                root.join("bin").display(),
                crate::serve::server_tools(root).display(),
                std::env::var("PATH").unwrap_or_default()
            ),
        )
        .env("SHELL", "/bin/sh")
        .env("CODEX_HOME", root.join("codex-home"))
        .env("AC_SLOTS", root.join("slots"))
        .env("AC_SLOT_COUNT", "5")
        .env("AC_REPOSITORIES", root.join("repositories.json"))
        .env(
            "AC_OVERLORD",
            std::fs::read_to_string(root.join("overlord")).unwrap(),
        )
        .env("AC_SECRET", "hidden");
    command
}

fn pickup_through(
    cli: &str,
    before_start: impl FnOnce(&mut Workspace, &Overlord),
    before_enter: impl FnOnce(&Path, &Overlord, &Value),
) {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    let stand = Overlord::start(&w, vec![]);
    discovery::install(&root, &stand, cli);
    w.start();
    seat_loop::ready_task(&w);
    w.apply(
        "other",
        "commander",
        json!({"operation":"discuss","target":{"kind":"task","id":TASK},"body":"Another discussion","session":null}),
    );
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":77,"started":5,"cwd":root.join("slots/1/tree")}),
    )]);
    before_start(&mut w, &stand);
    let started = worker_start(&root, &w, &["w5", TASK, "%1"])
        .output()
        .unwrap();
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    let (_created, record) = super::delivery::worker_helpers::worker_record(&stand, TASK);
    assert_eq!(record["agent"], cli);
    assert_eq!(record["resume_report"], Value::Null);
    assert_eq!(stand.posts(201).len(), 1, "one window only");
    let entered = stand
        .posts(200)
        .into_iter()
        .find(|post| {
            post["text"]
                .as_str()
                .is_some_and(|text| text.contains(" worker enter "))
        })
        .unwrap();
    let entry_name = entered["text"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .last()
        .unwrap()
        .to_owned();
    before_enter(&root, &stand, &record);
    discovery::enter(&root, &root, cli, &entry_name);
    w.stop();
}
