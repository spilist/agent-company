use super::Workspace;
use super::delivery::{Overlord, pane, until};
use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

const TASK: &str = "ws-request-task";
const STARTER: &str = "z-main";
const AGENT: &str = "#!/bin/sh\npwd > seen\nprintf '%s\\n' \"$@\" >> seen\nenv | cut -d= -f1 > seen.env\nn=0\nwhile [ ! -e go ] && [ $n -lt 600 ]; do sleep 0.1; n=$((n+1)); done\nexit 7\n";

fn git(project: &Path, args: &[&str]) {
    let identity = ["-c", "user.name=F", "-c", "user.email=f@example.test"];
    let mut git = Command::new("git");
    git.arg("-C").arg(project).args(identity).args(args);
    assert!(git.status().unwrap().success());
}

#[test]
fn the_controller_starts_one_worker_for_a_ready_task_and_it_reports_without_main() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    let project = root.join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(root.join("bin")).unwrap();
    git(&project, &["init", "--quiet"]);
    git(
        &project,
        &["commit", "--quiet", "--allow-empty", "--message", "First"],
    );
    std::fs::write(root.join("bin/codex"), AGENT).unwrap();
    std::fs::set_permissions(root.join("bin/codex"), PermissionsExt::from_mode(0o755)).unwrap();
    std::fs::write(
        root.join("repositories.json"),
        json!({"ac": project}).to_string(),
    )
    .unwrap();
    std::fs::create_dir(root.join("codex-home")).unwrap();
    std::fs::write(
        root.join("codex-home/auth.json"),
        json!({"tokens":{"account_id":"account-private"}}).to_string(),
    )
    .unwrap();
    std::fs::write(
        root.join("agents.json"),
        json!([{"agent":"codex","account":"codex:1a40d318853e04e906f7","enabled":true}])
            .to_string(),
    )
    .unwrap();
    std::fs::write(root.join("seat-enabled"), "").unwrap();
    std::fs::write(root.join("resume-enabled"), "").unwrap();
    let stand = Overlord::start(&w, vec![]);
    w.start();
    // Main owns management of returned conversations.
    w.apply(
        "starter",
        "commander",
        json!({"operation":"register","session":STARTER,"engine":"claude","provider_session":"main","label":STARTER}),
    );
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg(STARTER)
            .output()
            .unwrap()
            .status
            .success()
    );
    w.apply(
        "request",
        "commander",
        json!({"operation":"open","title":"Seat work","body":"Take it.","requirements":"Reports.","consumer":"commander","session":null}),
    );
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        "manage",
        "commander",
        json!({"operation":"grant","session":STARTER,"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"Main manages"}),
    );
    w.apply(
        "commission",
        "commander",
        json!({"operation":"commission","role":"main","sessions":[STARTER],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"Main owns returned conversations"}),
    );
    w.apply(
        "bind",
        STARTER,
        json!({"operation":"bind","commission":"commission","generation":0,"session":STARTER,"reason":"Main is active","evidence":[{"reference":"fixture","observation":"Main is registered"}]}),
    );
    w.apply(
        "other",
        "commander",
        json!({"operation":"discuss","target":{"kind":"task","id":TASK},"body":"Another discussion","session":null}),
    );
    // Shell pane the controller starts windows into. The stand answers every
    // create with pane %5, so the shell must be %5 in the claimed slot.
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":77,"started":5,"cwd":root.join("slots/1")}),
    )]);
    // Seat is off: nothing starts.
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert!(
        stand.posts(201).is_empty(),
        "a disabled loop starts nothing"
    );
    w.apply(
        "seat-on",
        "commander",
        json!({"operation":"seat_loop","enabled":true,"skip":[],"reason":"Turn it on"}),
    );
    let (_created, record) = super::delivery::worker_helpers::worker_record(&stand, TASK);
    assert_eq!(record["resume_report"], Value::Null);
    // The window stays single while the worker is on its way in.
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert_eq!(stand.posts(201).len(), 1, "one window only");
    // The started worker follows the member flow to a report; main only ever
    // lent a credential and bound a pane target.
    let entered = super::delivery::worker_helpers::worker_entry(&stand);
    let entry_name = entered["text"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .last()
        .unwrap()
        .to_owned();
    let worker_files = root.join("slots/1/tree/.worker");
    std::fs::write(worker_files.join("agent"), "123").unwrap();
    stand.set(vec![pane(
        "%5",
        "codex",
        "native-seat",
        "running",
        json!({"pid":123,"started":6,"cwd":root.join("slots/1"),"task":{"finished_at":null}}),
    )]);
    until("worker registration", || {
        w.credential(&entry_name).exists().then_some(())
    });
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
    assert_eq!(
        task["sorties"].as_array().unwrap().last().unwrap()["owner"],
        entry_name
    );
    let sortie = task["sorties"].as_array().unwrap().last().unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply(
        "seat-report",
        &entry_name,
        json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":sortie,"summary":"Seat loop started me and I reported.","evidence":[{"reference":"fixture","observation":"One loop start reported"}]}),
    );
    let reported = w.show();
    assert_eq!(
        reported["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == TASK)
            .unwrap()["state"]["phase"],
        "reported"
    );
    w.stop();
}
