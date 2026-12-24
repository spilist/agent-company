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

fn worker_start(root: &Path, w: &Workspace, args: &[&str], discover: bool) -> Command {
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
    if discover {
        command
            .env_remove("AC_WORKER_AGENTS")
            .env("AC_WORKER_MODEL_OPENCODE", "opencode-go/custom")
            .env("AC_WORKER_FREE_MODEL_OPENCODE", "opencode/custom-free");
    } else {
        command.env("AC_WORKER_AGENTS", root.join("agents.json"));
    }
    command
}

fn pickup_through(
    cli: &str,
    discover: bool,
    before_start: impl FnOnce(&mut Workspace, &Overlord),
    before_enter: impl FnOnce(&Path, &Overlord, &Value),
) {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    let stand = Overlord::start(&w, vec![]);
    if discover {
        discovery::install(&root, &stand, cli);
    }
    w.start();
    seat_loop::ready_task(&w);
    w.apply(
        "other",
        "commander",
        json!({"operation":"discuss","target":{"kind":"task","id":TASK},"body":"Another discussion","session":null}),
    );
    let cwd = if discover {
        root.join("slots/1/tree")
    } else {
        root.join("slots/1")
    };
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":77,"started":5,"cwd":cwd}),
    )]);
    before_start(&mut w, &stand);
    let started = worker_start(&root, &w, &["w5", TASK, "%1"], discover)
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
    if discover {
        before_enter(&root, &stand, &record);
        discovery::enter(&root, &root, cli, &entry_name);
        w.stop();
        return;
    }
    let worker_files = root.join("slots/1/tree/.worker/.ac");
    std::fs::write(worker_files.join("agent"), "123").unwrap();
    stand.set(vec![pane(
        "%5",
        "codex",
        "native-seat",
        "running",
        json!({"pid":123,"started":6,"cwd":cwd,"task":{"finished_at":null}}),
    )]);
    super::delivery::worker_helpers::registered(&w, &entry_name);
    w.apply(
        "seat-take",
        &entry_name,
        json!({"operation":"take","task":TASK,"expected":w.basis()}),
    );
    let taken = w.show();
    let task = taken["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == TASK)
        .unwrap();
    assert_eq!(task["state"]["phase"], "running");
    let latest = task["sorties"].as_array().unwrap().last().unwrap();
    assert_eq!(latest["owner"], entry_name);
    let sortie = &latest["id"];
    w.apply(
        "seat-report",
        &entry_name,
        json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":sortie,"summary":"Hand start reported.","evidence":[{"reference":"fixture","observation":"One start reported"}]}),
    );
    let reported = w.show();
    let codex = reported["seat"]["machines"][0]["agents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|agent| agent["name"] == "codex")
        .unwrap();
    assert_eq!(codex["last"]["task"], TASK);
    assert_eq!(
        reported["journal"]["tasks"][0]["state"]["phase"],
        "reported"
    );
    w.stop();
}

#[test]
fn a_skipped_cli_refuses_a_named_start_with_the_shared_reason() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    let project = seat_loop::project(&root);
    let stand = Overlord::start(&w, vec![]);
    w.start();
    seat_loop::ready_task(&w);
    w.apply(
        "skip-codex",
        "commander",
        json!({"operation":"seat_loop","enabled":true,"skip":["codex"],"reason":"Skip Codex","expected":0}),
    );
    let out = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args([
            "worker",
            "start",
            w.store.to_str().unwrap(),
            &w.endpoint,
            w.credential(STARTER).to_str().unwrap(),
            "named-skip",
            TASK,
            "codex",
            "%1",
        ])
        .env("HOME", &root)
        .env("CODEX_HOME", root.join("codex-home"))
        .env("AC_SLOTS", root.join("slots"))
        .env("AC_REPOSITORIES", root.join("worker-repositories.json"))
        .env(
            "AC_OVERLORD",
            std::fs::read_to_string(root.join("overlord")).unwrap(),
        )
        .env(
            "PATH",
            format!(
                "{}:{}",
                root.join("bin").display(),
                std::env::var("PATH").unwrap()
            ),
        )
        .current_dir(&project)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{stderr}");
    assert!(
        stderr.contains("codex is skipped on this machine in Settings"),
        "{stderr}"
    );
    assert!(!stand.requested_window());
    assert!(!root.join("slots/1").exists());
    w.stop();
}
