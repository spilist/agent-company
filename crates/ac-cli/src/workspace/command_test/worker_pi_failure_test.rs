use super::*;
use sha2::{Digest, Sha256};
use std::process::Stdio;

#[test]
fn a_refused_pi_entry_records_status_and_releases_its_window_and_slot() {
    let (w, stand, root) = fixture();
    let (project, bin) = (root.join("project"), root.join("bin"));
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    git(&project, &["init", "--quiet"]);
    git(&project, &["commit", "--quiet", "--allow-empty", "--message", "First"]);
    for (name, body) in [
        ("codex", AGENT),
        ("pi", "#!/bin/sh\nprintf '1.10.0\\n'\n"),
    ] {
        let path = bin.join(name);
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(path, PermissionsExt::from_mode(0o755)).unwrap();
    }
    w.apply(
        "request",
        "commander",
        json!({"operation":"open","title":"Note","body":"Write a note","requirements":"A note exists.","consumer":"commander"}),
    );
    register_starter(&w);

    let mut path = bin.as_os_str().to_os_string();
    path.push(":");
    path.push(std::env::var_os("PATH").unwrap());
    let installed = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "install-pi"])
        .env("HOME", &root)
        .env("PATH", path)
        .output()
        .unwrap();
    assert!(
        installed.status.success(),
        "{}",
        String::from_utf8_lossy(&installed.stderr)
    );
    let mut vault = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["vault", "import", "ac", "worker-codex"])
        .env("HOME", &root)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    use std::io::Write;
    vault
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"OPENGATEWAY_API_KEY=fixture-opengateway-value\n")
        .unwrap();
    assert!(vault.wait().unwrap().success());
    let account: String = Sha256::digest(b"worker-codex")
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let agents = root.join(".config/agent-company");
    std::fs::create_dir_all(&agents).unwrap();
    std::fs::write(
        agents.join("worker-agents.json"),
        json!([{"agent":"pi","account":format!("opengateway:{}", &account[..20]),"enabled":true}])
            .to_string(),
    )
    .unwrap();

    let slot = format!("{}/slots/1", root.display());
    let tree = format!("{slot}/tree");
    let files = format!("{tree}/.worker/.ac");
    stand.extensions(vec![
        json!({"id":"pi","kind":"agent","builtin":true,"enabled":true,"missing_requires":[]}),
    ]);
    stand.set(vec![pane(
        "%5",
        "shell",
        "thread-9",
        "running",
        json!({"session_id":null,"pid":77,"started":5,"cwd":tree}),
    )]);
    std::fs::write(root.join(".pi/agent/settings.json"), br#"{"showHardwareCursor":false}"#).unwrap();
    let started = begin(&w, "w5", "pi", "%1").output().unwrap();
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );

    let refused = worker(&w, "%5", &["enter", "w5"]).output().unwrap();
    let said = String::from_utf8_lossy(&refused.stderr);
    assert_eq!(refused.status.code(), Some(2), "{said}");
    assert!(said.contains("showHardwareCursor=false"), "{said}");
    let status = std::fs::read_to_string(Path::new(&files).join("status")).unwrap();
    assert!(status.starts_with("not started: "), "{status}");
    assert!(status.contains("showHardwareCursor=false"), "{status}");

    let shell = pane(
        "%5",
        "shell",
        "thread-9",
        "running",
        json!({"session_id":null,"pid":77,"started":5,"cwd":tree}),
    );
    stand.set(vec![shell]);
    assert_eq!(pass(&w), "ended");
    stand.set(vec![]);
    assert_eq!(pass(&w), "released");
    assert!(!Path::new(&files).exists());

    std::fs::remove_file(root.join(".pi/agent/settings.json")).unwrap();
    stand.set(vec![pane(
        "%5",
        "shell",
        "thread-9",
        "running",
        json!({"session_id":null,"pid":78,"started":6,"cwd":tree}),
    )]);
    let next = begin(&w, "w6", "pi", "%1").output().unwrap();
    assert!(
        next.status.success(),
        "{}",
        String::from_utf8_lossy(&next.stderr)
    );
    let entered = worker(&w, "%5", &["enter", "w6"]).output().unwrap();
    assert!(
        entered.status.success(),
        "{}",
        String::from_utf8_lossy(&entered.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(Path::new(&files).join("status")).unwrap(),
        "0"
    );
}
