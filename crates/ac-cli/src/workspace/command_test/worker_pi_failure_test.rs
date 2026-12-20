use super::*;
use sha2::{Digest, Sha256};
use std::{io::Write, process::Stdio};

fn install_pi(bin: &Path) {
    let pi_path = bin.join("pi");
    std::fs::write(&pi_path, AGENT).unwrap();
    std::fs::set_permissions(&pi_path, PermissionsExt::from_mode(0o755)).unwrap();
}

fn import_key(root: &Path) {
    let mut vault = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["vault", "import", "ac", "worker-codex"])
        .env("HOME", root)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    vault
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"OPENGATEWAY_API_KEY=fixture-opengateway-value\n")
        .unwrap();
    assert!(vault.wait().unwrap().success());
}

fn managed_pi() -> (Workspace, Overlord, PathBuf) {
    let (w, stand, root) = fixture();
    let (project, bin) = (root.join("project"), root.join("bin"));
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    git(&project, &["init", "--quiet"]);
    git(
        &project,
        &["commit", "--quiet", "--allow-empty", "--message", "First"],
    );
    let codex = bin.join("codex");
    std::fs::write(&codex, AGENT).unwrap();
    std::fs::set_permissions(&codex, PermissionsExt::from_mode(0o755)).unwrap();
    install_pi(&bin);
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
    import_key(&root);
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
    stand.extensions(vec![
        json!({"id":"pi","kind":"agent","builtin":true,"enabled":true,"missing_requires":[]}),
    ]);
    (w, stand, root)
}

#[test]
fn a_refused_pi_entry_records_status_and_releases_its_window_and_slot() {
    let (w, stand, root) = managed_pi();
    let bin = root.join("bin");
    let delete_pi = bin.join("pi.delete");
    let slot = format!("{}/slots/1", root.display());
    let tree = format!("{slot}/tree");
    let files = format!("{tree}/.worker/.ac");
    stand.set(vec![pane(
        "%5",
        "shell",
        "thread-9",
        "running",
        json!({"session_id":null,"pid":77,"started":5,"cwd":tree}),
    )]);
    std::fs::write(
        root.join(".pi/agent/settings.json"),
        br#"{"showHardwareCursor":false}"#,
    )
    .unwrap();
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
    assert!(!Path::new(&files).join("entered").exists());
    let retried = worker(&w, "%5", &["enter", "w5"]).output().unwrap();
    let said = String::from_utf8_lossy(&retried.stderr);
    assert_eq!(retried.status.code(), Some(2), "{said}");
    assert!(said.contains("showHardwareCursor=false"), "{said}");
    assert_eq!(
        std::fs::read_to_string(Path::new(&files).join("status")).unwrap(),
        status
    );
    assert!(!Path::new(&files).join("entered").exists());

    let shell = pane(
        "%5",
        "shell",
        "thread-9",
        "running",
        json!({"session_id":null,"pid":77,"started":5,"cwd":tree}),
    );
    stand.set(vec![shell]);
    let before_close = stand.posts(200).len();
    assert_eq!(pass_named(&w, "w5"), "ended");
    assert_eq!(
        &stand.posts(200)[before_close..],
        &[
            json!({"pane":"%5","key":"C-b"}),
            json!({"pane":"%5","text":"x"}),
        ]
    );
    stand.set(vec![]);
    assert_eq!(pass_named(&w, "w5"), "released");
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
    std::fs::write(&delete_pi, "").unwrap();
    let spawn_refused = worker(&w, "%5", &["enter", "w6"]).output().unwrap();
    let said = String::from_utf8_lossy(&spawn_refused.stderr);
    assert_eq!(spawn_refused.status.code(), Some(2), "{said}");
    assert!(said.contains("No such file"), "{said}");
    assert!(
        std::fs::read_to_string(Path::new(&files).join("status"))
            .unwrap()
            .contains("No such file")
    );
    let shell = pane(
        "%5",
        "shell",
        "thread-9",
        "running",
        json!({"session_id":null,"pid":78,"started":6,"cwd":tree}),
    );
    stand.set(vec![shell.clone()]);
    let before_close = stand.posts(200).len();
    assert_eq!(pass_named(&w, "w6"), "ended");
    assert_eq!(
        &stand.posts(200)[before_close..],
        &[
            json!({"pane":"%5","key":"C-b"}),
            json!({"pane":"%5","text":"x"}),
        ]
    );
    stand.set(vec![]);
    assert_eq!(pass_named(&w, "w6"), "released");
    assert!(!Path::new(&files).exists());

    std::fs::remove_file(&delete_pi).unwrap();
    install_pi(&bin);
    stand.set(vec![shell.clone()]);
    let next = begin(&w, "w7", "pi", "%1").output().unwrap();
    assert!(
        next.status.success(),
        "{}",
        String::from_utf8_lossy(&next.stderr)
    );
    let removed = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["vault", "delete", "ac", "worker-codex"])
        .env("HOME", &root)
        .output()
        .unwrap();
    assert!(
        removed.status.success(),
        "{}",
        String::from_utf8_lossy(&removed.stderr)
    );
    let keyless = worker(&w, "%5", &["enter", "w7"]).output().unwrap();
    let said = String::from_utf8_lossy(&keyless.stderr);
    assert_eq!(keyless.status.code(), Some(2), "{said}");
    assert!(said.contains("Missing OPENGATEWAY_API_KEY"), "{said}");
    assert!(
        std::fs::read_to_string(Path::new(&files).join("status"))
            .unwrap()
            .contains("Missing OPENGATEWAY_API_KEY")
    );
    stand.set(vec![shell.clone()]);
    let before_close = stand.posts(200).len();
    assert_eq!(pass_named(&w, "w7"), "ended");
    assert_eq!(
        &stand.posts(200)[before_close..],
        &[
            json!({"pane":"%5","key":"C-b"}),
            json!({"pane":"%5","text":"x"}),
        ]
    );
    stand.set(vec![]);
    assert_eq!(pass_named(&w, "w7"), "released");
    assert!(!Path::new(&files).exists());

    import_key(&root);
    stand.set(vec![pane(
        "%5",
        "shell",
        "thread-9",
        "running",
        json!({"session_id":null,"pid":79,"started":7,"cwd":tree}),
    )]);
    let next = begin(&w, "w8", "pi", "%1").output().unwrap();
    assert!(
        next.status.success(),
        "{}",
        String::from_utf8_lossy(&next.stderr)
    );
    let not_a_directory = root.join("not-a-directory");
    std::fs::write(&not_a_directory, b"").unwrap();
    let handoff_refused = worker(&w, "%5", &["enter", "w8"])
        .env("TMPDIR", &not_a_directory)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&handoff_refused.stderr);
    assert_eq!(handoff_refused.status.code(), Some(2), "{said}");
    assert!(said.contains("Not a directory"), "{said}");
    let status = std::fs::read_to_string(Path::new(&files).join("status")).unwrap();
    assert!(status.starts_with("not started: "), "{status}");
    assert!(status.contains("Not a directory"), "{status}");
    assert!(!Path::new(&files).join("entered").exists());
    let pi_wait = bin.join("pi.wait");
    std::fs::write(&pi_wait, b"").unwrap();
    let entered = worker(&w, "%5", &["enter", "w8"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    super::super::until("the retried Pi entry", || {
        Path::new(&files).join("entered").exists().then_some(())
    });
    assert!(!Path::new(&files).join("status").exists());
    assert!(!Path::new(&files).join("exit").exists());
    std::fs::remove_file(pi_wait).unwrap();
    let entered = entered.wait_with_output().unwrap();
    assert!(
        entered.status.success(),
        "{}",
        String::from_utf8_lossy(&entered.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(Path::new(&files).join("status")).unwrap(),
        "0"
    );

    let slot2 = format!("{}/slots/2", root.display());
    let tree2 = format!("{slot2}/tree");
    let files2 = format!("{tree2}/.worker/.ac");
    stand.set(vec![pane(
        "%5",
        "shell",
        "thread-9",
        "running",
        json!({"session_id":null,"pid":80,"started":8,"cwd":tree2}),
    )]);
    let next = begin(&w, "w9", "pi", "%1").output().unwrap();
    assert!(
        next.status.success(),
        "{}",
        String::from_utf8_lossy(&next.stderr)
    );
    std::fs::create_dir_all(Path::new(&files2).join("agent")).unwrap();
    let agent_refused = worker(&w, "%5", &["enter", "w9"]).output().unwrap();
    let said = String::from_utf8_lossy(&agent_refused.stderr);
    assert_eq!(agent_refused.status.code(), Some(2), "{said}");
    assert!(said.contains("Is a directory"), "{said}");
    let status = std::fs::read_to_string(Path::new(&files2).join("status")).unwrap();
    assert!(status.starts_with("not started: "), "{status}");
    assert!(!Path::new(&files2).join("entered").exists());
    let before_close = stand.posts(200).len();
    assert_eq!(pass_named(&w, "w9"), "ended");
    assert_eq!(
        &stand.posts(200)[before_close..],
        &[
            json!({"pane":"%5","key":"C-b"}),
            json!({"pane":"%5","text":"x"}),
        ]
    );
    stand.set(vec![]);
    assert_eq!(pass_named(&w, "w9"), "released");
    assert!(!Path::new(&files2).exists());
}

fn pass_named(w: &Workspace, name: &str) -> Value {
    let (store, key) = (w.store.to_str().unwrap(), w.credential(STARTER));
    let args = ["pass", store, &w.endpoint, key.to_str().unwrap(), name];
    let output = worker(w, "", &args).output().unwrap();
    super::super::worker_helpers::pass_standing(output)
}

#[test]
fn a_reported_pi_waits_for_child_exit_and_a_fresh_vacancy() {
    let (w, controller, root) = managed_pi();
    let tree = root.join("slots/1/tree");
    let files = tree.join(".worker/.ac");
    let shell = pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"session_id":null,"pid":77,"started":5,"cwd":tree}),
    );
    controller.set(vec![shell.clone()]);
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("z-manage", "commander", json!({"operation":"grant","session":STARTER,"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"The starter manages this task"}));
    w.apply("main-commission", "commander", json!({"operation":"commission","role":"main","sessions":[STARTER],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"Main owns returned conversations"}));
    w.apply("main-bind", STARTER, json!({"operation":"bind","commission":"main-commission","generation":0,"session":STARTER,"reason":"Main is active","evidence":[{"reference":"fixture","observation":"Main is registered"}]}));
    assert!(
        begin(&w, "w5", "pi", "%1")
            .output()
            .unwrap()
            .status
            .success()
    );
    let stand = Overlord::start(&w, vec![]);
    let wait = root.join("bin/pi.wait");
    std::fs::write(&wait, "").unwrap();
    let mut child = worker(&w, "%5", &["enter", "w5"]).spawn().unwrap();
    let pid = until("managed Pi", || {
        assert!(child.try_wait().unwrap().is_none());
        std::fs::read_to_string(files.join("agent"))
            .ok()?
            .parse::<u32>()
            .ok()
    });
    let session = |id: &str, state: &str| {
        pane(
            "%5",
            "pi",
            id,
            state,
            json!({"pid":pid,"started":5,"cwd":tree,"task":{"finished_at":9}}),
        )
    };
    stand.set(vec![session("native", "working")]);
    assert_eq!(pass(&w), "seen");
    w.apply(
        "take",
        "w5",
        json!({"operation":"take","task":TASK,"expected":w.basis()}),
    );
    w.apply("report","w5",json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":"ws-take","summary":"Done.","evidence":[{"reference":"fixture","observation":"Seen."}]}));
    stand.set(vec![session("native", "idle")]);
    let before = stand.posts(200).len();
    stand.draft("u");
    let _ = pass_command(&w).output().unwrap();
    assert!(!files.join("exit").exists());
    stand.draft("");
    assert_eq!(pass(&w), "finished");
    stand.set(vec![session("replacement", "working")]);
    assert_eq!(pass(&w), "retiring");
    stand.set(vec![]);
    assert_eq!(pass(&w), "retiring");
    assert!(w.credential("w5").exists());
    std::fs::remove_file(wait).unwrap();
    assert!(child.wait().unwrap().success());
    stand.set(vec![shell.clone()]);
    assert_eq!(pass(&w), "retiring");
    for live in [
        json!({"pane":"%5","cwd":"/other"}),
        json!({"pane":"%6","cwd":tree.join("src")}),
        json!({}),
    ] {
        stand.set(vec![]);
        stand.then(vec![live]);
        let refused = pass_command(&w).output().unwrap();
        assert!(!refused.status.success());
        assert!(files.exists() && w.credential("w5").exists());
    }
    stand.set(vec![]);
    stand.then(vec![]);
    stand.then(vec![shell]);
    let returned = pass_command(&w).output().unwrap();
    let posts = stand.posts(200);
    assert_eq!(posts.len(), before + 1, "{:?}", &posts[before..]);
    assert!(!returned.status.success());
    assert!(String::from_utf8_lossy(&returned.stderr).contains("appeared before release"));
    assert!(files.exists() && w.credential("w5").exists());
    stand.set(vec![]);
    assert_eq!(pass(&w), "released");
    assert!(!files.exists() && !w.credential("w5").exists());
    let posts = stand.posts(200);
    let keys = &posts[before..];
    assert_eq!(keys.len(), 1, "{keys:?}");
    assert_eq!(keys[0]["key"], "C-d");
    assert_eq!(keys[0]["expect_idle"], true);
    assert_eq!(keys[0]["expect_session_id"], "native");
}
