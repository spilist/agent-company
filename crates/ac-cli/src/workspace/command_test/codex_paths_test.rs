use super::*;
use std::{
    fs,
    process::{Command, Stdio},
};

const PEER: &str = r#"
request=$(cat)
case "$request" in
  *'"op":"discover"'*)
    printf '%s' '{"act":"offers","offers":[{"task":"ws-request-task","repository":"ac"}],"held":[]}'
    ;;
  *)
    printf '%s' '{"act":"reserved","name":"peer-worker","task":"ws-request-task","repository":"ac","skip":[],"tail":""}'
    ;;
esac
"#;

#[test]
fn every_codex_start_path_binds_and_reenters_its_effective_settings() {
    for row in rows() {
        let mut w = Workspace::empty();
        let root = w.directory.path().to_path_buf();
        fixture(&root, &row);
        let stand = Overlord::start(&w, vec![]);
        w.start();
        seat_loop::ready_task(&w);
        stand.set(vec![pane(
            "%5",
            "shell",
            "",
            "running",
            json!({"pid":77,"started":5,"cwd":root.join("slots/1")}),
        )]);
        let mut started = None;
        match row.path {
            PathKind::Rotation => seat_loop::enable(&w),
            PathKind::Peer => {
                let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
                command
                    .args(["worker", "peer"])
                    .arg(root.join("peer-store"))
                    .arg(&w.endpoint)
                    .arg("%1")
                    .arg("--")
                    .arg("/bin/sh")
                    .arg("-c")
                    .arg(PEER);
                start_env(&mut command, &root, &row);
                let output = command.output().unwrap();
                assert!(
                    output.status.success(),
                    "{}: {}",
                    row.label,
                    String::from_utf8_lossy(&output.stderr)
                );
            }
            PathKind::NamedProfile | PathKind::NamedOwn | PathKind::NamedDefault => {
                let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
                command
                    .args(["worker", "start"])
                    .arg(&w.store)
                    .arg(&w.endpoint)
                    .arg(w.credential(STARTER))
                    .args(["probe", TASK, "codex", "%1"]);
                start_env(&mut command, &root, &row);
                started = Some(
                    command
                        .stdout(Stdio::piped())
                        .stderr(Stdio::piped())
                        .spawn()
                        .unwrap(),
                );
            }
        }
        let name = typed_name(&stand);
        let created = stand.posts(201);
        assert_eq!(created.len(), 1, "{}: {created:?}", row.label);
        let before_window: Value =
            serde_json::from_str(created[0]["record"].as_str().unwrap()).unwrap();
        assert!(
            before_window["account_binding"].is_object(),
            "{}: binding not written before window: {before_window}",
            row.label
        );
        let files = root.join("slots/1/tree/.worker/.ac");
        let bytes = fs::read_to_string(files.join("worker.json")).unwrap();
        let record: Value = serde_json::from_str(&bytes).unwrap();
        assert_eq!(record["agent"], "codex", "{}: {record}", row.label);
        assert!(
            !record.to_string().contains(KEY),
            "{}: secret in {record}",
            row.label
        );
        let binding = &record["account_binding"];
        assert!(binding.is_object(), "{}: {record}", row.label);
        assert_eq!(binding["agent"], "codex", "{}: {binding}", row.label);
        assert_eq!(
            binding["account"],
            (row.account)(),
            "{}: {binding}",
            row.label
        );
        assert_eq!(binding["home"], json!(root), "{}: {binding}", row.label);
        assert_eq!(
            binding["config"],
            json!(root.join("codex-home")),
            "{}: {binding}",
            row.label
        );
        assert_eq!(
            binding["path"],
            json!(format!("{}:/usr/bin:/bin", root.join("bin").display())),
            "{}: {binding}",
            row.label
        );
        assert_eq!(
            binding["executable"],
            json!(root.join("bin/codex")),
            "{}: {binding}",
            row.label
        );
        assert_eq!(
            binding["route"],
            row.route.clone().unwrap_or(Value::Null),
            "{}: {binding}",
            row.label
        );
        assert_eq!(
            binding["own_sign_in_chosen"].as_bool().unwrap_or(false),
            row.own,
            "{}: {binding}",
            row.label
        );
        for (tamper_kind, refusal) in cases(&row) {
            let undo = tamper(&root, tamper_kind);
            let refused = enter(&root, &name);
            assert!(!refused.status.success(), "{}: {refused:?}", row.label);
            let stderr = String::from_utf8_lossy(&refused.stderr);
            assert!(stderr.contains(refusal), "{}: {stderr}", row.label);
            for artifact in [
                &refused.stderr,
                &fs::read(files.join("status")).unwrap_or_default(),
            ] {
                let text = String::from_utf8_lossy(artifact);
                assert!(!text.contains(KEY), "{}: secret {text}", row.label);
                assert!(
                    !text.contains(&root.display().to_string()),
                    "{}: {text}",
                    row.label
                );
            }
            assert!(
                !root.join("slots/1/seen").exists(),
                "{}: launched",
                row.label
            );
            assert!(
                !files.join("entered").exists(),
                "{}: marked entered",
                row.label
            );
            restore(&root, undo);
        }
        let entered = enter(&root, &name);
        assert!(
            entered.status.success(),
            "{}: {}",
            row.label,
            String::from_utf8_lossy(&entered.stderr)
        );
        verify_entered(&root, &row);
        if let Some(child) = started {
            let output = child.wait_with_output().unwrap();
            assert!(
                output.status.success(),
                "{}: {}",
                row.label,
                String::from_utf8_lossy(&output.stderr)
            );
        }
        w.stop();
    }
}

#[test]
fn a_named_codex_start_without_a_readable_login_creates_nothing() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    let row = Row {
        label: "missing login",
        path: PathKind::NamedDefault,
        setting: None,
        profile_arg: None,
        route: None,
        own: false,
        account: default_account,
    };
    fixture(&root, &row);
    fs::remove_file(root.join("codex-home/auth.json")).unwrap();
    let stand = Overlord::start(&w, vec![]);
    w.start();
    seat_loop::ready_task(&w);
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command
        .args(["worker", "start"])
        .arg(&w.store)
        .arg(&w.endpoint)
        .arg(w.credential(STARTER))
        .args(["probe", TASK, "codex", "%1"]);
    start_env(&mut command, &root, &row);
    let output = command.output().unwrap();
    assert!(!output.status.success(), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("Cannot read the CLI account configuration"),
        "{stderr}"
    );
    assert!(!stderr.contains(KEY), "{stderr}");
    assert!(!stderr.contains(&root.display().to_string()), "{stderr}");
    assert!(stand.posts(201).is_empty());
    assert!(stand.posts(200).is_empty());
    assert!(!root.join("slots/1").exists());
    assert!(!root.join("slots/1/tree/.worker/.ac/entered").exists());
    assert!(!w.credential("probe").exists());
    w.stop();
}

#[test]
fn a_named_start_of_another_cli_still_records_no_binding() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    let row = Row {
        label: "named claude",
        path: PathKind::NamedDefault,
        setting: None,
        profile_arg: None,
        route: None,
        own: false,
        account: default_account,
    };
    fixture(&root, &row);
    let stand = Overlord::start(&w, vec![]);
    w.start();
    seat_loop::ready_task(&w);
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":77,"started":5,"cwd":root.join("slots/1/tree")}),
    )]);
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command
        .args(["worker", "start"])
        .arg(&w.store)
        .arg(&w.endpoint)
        .arg(w.credential(STARTER))
        .args(["probe", TASK, "claude", "%1"]);
    start_env(&mut command, &root, &row);
    let mut started = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = typed_name(&stand);
    let record: Value = serde_json::from_str(
        &fs::read_to_string(root.join("slots/1/tree/.worker/.ac/worker.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(record["agent"], "claude", "{record}");
    assert!(record.get("account_binding").is_none(), "{record}");
    started.kill().unwrap();
    let _ = started.wait();
    w.stop();
}
