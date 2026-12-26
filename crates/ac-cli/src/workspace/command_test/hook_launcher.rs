use super::*;
use sha2_10::{Digest, Sha256};
use std::{
    io::Read,
    os::{fd::OwnedFd, unix::net::UnixStream},
    process::{Child, Command, Stdio},
};

fn checkout(w: &super::super::super::super::Workspace) -> PathBuf {
    let root = w.directory.path().join("checkout");
    let dir = root.join(".tools/context-generations/gen.test");
    std::fs::create_dir_all(&dir).unwrap();
    let binary = dir.join("ac-context");
    crate::fixture::executable::install(Path::new(env!("CARGO_BIN_EXE_ac")), &binary);
    let mut strip = Command::new("strip");
    assert!(strip.arg(&binary).status().unwrap().success());
    let hash = Sha256::digest(std::fs::read(&binary).unwrap());
    let manifest = format!("{hash:x}  .tools/context-generations/gen.test/ac-context\n");
    std::fs::write(dir.join("binary.manifest"), manifest).unwrap();
    let current = root.join(".tools/context-current");
    std::os::unix::fs::symlink("context-generations/gen.test", current).unwrap();
    std::fs::create_dir(root.join("bin")).unwrap();
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_ac"), root.join("bin/ac")).unwrap();
    root
}

fn launch(root: &Path, runtime: &Path, name: &str, more: Value, to: Stdio) -> Child {
    let mut event = json!({"hook_event_name":name,"session_id":OWN});
    let more = more.as_object().unwrap().clone();
    event.as_object_mut().unwrap().extend(more);
    let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["conversations", "launch", "claude"])
        .current_dir(root)
        .env_clear()
        .env(
            "PATH",
            format!("{}:/usr/bin:/bin", root.join("bin").display()),
        )
        .env("HOME", root)
        .env("CLAUDE_PROJECT_DIR", root)
        .env("XDG_RUNTIME_DIR", runtime)
        .stdin(Stdio::piped())
        .stdout(to)
        .spawn()
        .unwrap();
    let event = event.to_string();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(event.as_bytes())
        .unwrap();
    child
}

fn read(root: &Path, runtime: &Path, name: &str, more: Value) -> String {
    said(launch(root, runtime, name, more, Stdio::piped()))
}

fn unread(root: &Path, runtime: &Path, name: &str, more: Value) {
    let (output, reader) = UnixStream::pair().unwrap();
    drop(reader);
    let to = Stdio::from(OwnedFd::from(output));
    launch(root, runtime, name, more, to).wait().unwrap();
}

fn blocked() -> (Stdio, UnixStream) {
    let (mut output, reader) = UnixStream::pair().unwrap();
    output.set_nonblocking(true).unwrap();
    for size in [4096, 1] {
        while output.write(&vec![0; size]).is_ok() {}
    }
    output.set_nonblocking(false).unwrap();
    (Stdio::from(OwnedFd::from(output)), reader)
}

fn until_answered(runtime: &Path) {
    let receipts = runtime.join("agent-company/receipts");
    let written = |path: PathBuf| std::fs::metadata(path).is_ok_and(|file| file.len() > 0);
    crate::duty::until("the hook has answered", 30, || {
        std::fs::read_dir(&receipts)
            .is_ok_and(|mut all| all.any(|one| one.is_ok_and(|one| written(one.path()))))
    });
    for name in ["reply-fault", "reply-hint"] {
        let memory = runtime.join("agent-company").join(name).join(OWN);
        crate::duty::until("the hook has released its memory", 30, || {
            std::fs::File::open(&memory).map_or(true, |file| file.try_lock().is_ok())
        });
    }
}

fn refusing(w: &super::super::super::super::Workspace, name: &str) -> PathBuf {
    let endpoint = controller_whose_claims_answer(
        Arc::new(AtomicU16::new(409)),
        Arc::new(AtomicUsize::new(0)),
        Arc::new(AtomicU16::new(200)),
    );
    slow_runtime(w, &endpoint, name).0
}

#[test]
fn a_notice_the_launcher_could_not_write_out_is_told_by_the_next_call() {
    let (w, _stand, _thread) = begun("claude", vec![]);
    super::super::bind_main(&w);
    let _ = super::super::handed(&w);
    let root = checkout(&w);
    let lost_then_told = |runtime: &Path, event: &str, more: Value, notice: &str| {
        unread(&root, runtime, event, more.clone());
        let next = read(&root, runtime, event, more.clone());
        assert!(
            told(&next).is_some_and(|text| text.contains(notice)),
            "{next}"
        );
        read(&root, runtime, event, more)
    };
    let refused = refusing(&w, "refused");
    let receipts = |runtime: &Path| runtime.join("agent-company/receipts");
    std::fs::create_dir_all(receipts(&refused)).unwrap();
    let left = std::fs::File::create(receipts(&refused).join("left")).unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(90_000);
    left.set_modified(old).unwrap();
    let after = lost_then_told(&refused, "PostToolBatch", json!({}), "HTTP 409");
    assert_eq!(after, "");
    assert!(!receipts(&refused).join("left").exists());

    let unreceipted = refusing(&w, "unreceipted");
    std::fs::write(receipts(&unreceipted), "in the way").unwrap();
    lost_then_told(&unreceipted, "PostToolBatch", json!({}), "HTTP 409");

    let runtime = w.directory.path().join("run");
    let active = json!({"stop_hook_active":true});
    for _ in 0..3 {
        let output = read(&root, &runtime, "Stop", active.clone());
        let output: Value = serde_json::from_str(&output).unwrap();
        assert_eq!(output["decision"], "block", "{output}");
    }
    let after = lost_then_told(&runtime, "Stop", active, "Stop limit reached");
    assert_eq!(after, "");
}

fn seal_sources(root: &Path) {
    std::fs::create_dir(root.join("crates")).unwrap();
    let mut manifest = String::new();
    for file in [
        ".claude/settings.json",
        ".codex/hooks.json",
        "vendor/overlord/src/file_state/input_box/row.rs",
        "tools/xtask/main.rs",
        "Cargo.toml",
        "Cargo.lock",
        "rust-toolchain.toml",
    ] {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
        manifest.push_str(&format!("{:x}  {file}\n", Sha256::digest(b"")));
    }
    let sealed = root.join(".tools/context-generations/gen.test/source.manifest");
    std::fs::write(sealed, manifest).unwrap();
}

fn age_notices(runtime: &Path) {
    let memory = runtime.join("agent-company/context-fault");
    for session in std::fs::read_dir(memory).unwrap() {
        for file in std::fs::read_dir(session.unwrap().path()).unwrap() {
            super::super::hook_fault::age_file(&file.unwrap().path());
        }
    }
}

#[test]
fn a_held_fresh_delivery_records_nothing_after_a_later_stale_notice() {
    let (w, _stand, _thread) = begun("claude", vec![]);
    let (root, runtime) = (checkout(&w), refusing(&w, "slow"));
    seal_sources(&root);
    let (to, mut reader) = blocked();
    let mut fresh = launch(&root, &runtime, "PostToolBatch", json!({}), to);
    until_answered(&runtime);
    std::fs::write(root.join("tools/xtask/main.rs"), "changed").unwrap();
    let transcript = root.join("transcript");
    let prompt = json!({"turn_id":"t","prompt":"p","transcript_path":transcript});
    let stale = || read(&root, &runtime, "UserPromptSubmit", prompt.clone());
    let first = stale();
    assert!(first.contains("last verified"), "{first}");
    reader.read_to_end(&mut Vec::new()).unwrap();
    assert!(fresh.wait().unwrap().success());
    age_notices(&runtime);
    let next = stale();
    assert!(!next.contains("last verified"), "{next}");
}
