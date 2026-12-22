use super::*;
use sha2_10::{Digest, Sha256};
use std::{
    io::Read,
    os::{fd::OwnedFd, unix::net::UnixStream},
    path::Path,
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
    launch_as("claude", root, runtime, name, more, to)
}

fn launch_as(cli: &str, root: &Path, runtime: &Path, name: &str, more: Value, to: Stdio) -> Child {
    let mut event = json!({"hook_event_name":name,"session_id":OWN});
    let more = more.as_object().unwrap().clone();
    event.as_object_mut().unwrap().extend(more);
    let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["conversations", "launch", cli])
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

fn refusing(w: &super::super::super::super::Workspace) -> PathBuf {
    let endpoint = controller_whose_claims_answer(
        Arc::new(AtomicU16::new(409)),
        Arc::new(AtomicUsize::new(0)),
        Arc::new(AtomicU16::new(200)),
    );
    slow_runtime(w, &endpoint).0
}

#[test]
fn a_fault_the_launcher_could_not_write_out_is_told_by_the_next_call() {
    let (w, _stand, _thread) = begun("claude", vec![]);
    let (root, runtime) = (checkout(&w), refusing(&w));
    let call = || read(&root, &runtime, "PostToolBatch", json!({}));
    unread(&root, &runtime, "PostToolBatch", json!({}));
    let next = call();
    assert!(
        told(&next).is_some_and(|text| text.contains("HTTP 409")),
        "{next}"
    );
    assert_eq!(call(), "");
}

#[test]
fn a_launcher_killed_before_its_write_leaves_the_fault_untold() {
    let (w, _stand, _thread) = begun("claude", vec![]);
    let (root, runtime) = (checkout(&w), refusing(&w));
    let (to, mut reader) = blocked();
    let mut launcher = launch(&root, &runtime, "PostToolBatch", json!({}), to);
    until_answered(&runtime);
    launcher.kill().unwrap();
    launcher.wait().unwrap();
    reader.read_exact(&mut [0]).unwrap();
    let next = read(&root, &runtime, "PostToolBatch", json!({}));
    assert!(
        told(&next).is_some_and(|text| text.contains("HTTP 409")),
        "{next}"
    );
}

#[test]
fn a_stop_limit_name_the_launcher_could_not_write_out_is_told_by_the_next_call() {
    let (w, _stand, _thread) = begun("claude", vec![]);
    super::super::bind_main(&w);
    let _ = super::super::handed(&w);
    let (root, runtime) = (checkout(&w), w.directory.path().join("run"));
    let active = json!({"stop_hook_active":true});
    let call = || read(&root, &runtime, "Stop", active.clone());
    for _ in 0..3 {
        let output: Value = serde_json::from_str(&call()).unwrap();
        assert_eq!(output["decision"], "block", "{output}");
    }
    unread(&root, &runtime, "Stop", active.clone());
    let next = call();
    assert!(
        told(&next).is_some_and(|text| text.contains("Stop limit reached")),
        "{next}"
    );
    assert_eq!(call(), "");
}

#[test]
fn a_fault_is_not_recorded_when_the_launcher_has_no_receipt_to_offer() {
    let (w, _stand, _thread) = begun("claude", vec![]);
    let (root, runtime) = (checkout(&w), refusing(&w));
    std::fs::write(runtime.join("agent-company/receipts"), "in the way").unwrap();
    unread(&root, &runtime, "PostToolBatch", json!({}));
    let next = read(&root, &runtime, "PostToolBatch", json!({}));
    assert!(
        told(&next).is_some_and(|text| text.contains("HTTP 409")),
        "{next}"
    );
}

#[test]
fn a_late_delivery_does_not_undo_the_success_seen_while_it_was_blocked() {
    let (w, _stand, _thread) = begun("claude", vec![]);
    let answer = Arc::new(AtomicU16::new(409));
    let endpoint = controller_whose_claims_answer(
        answer.clone(),
        Arc::new(AtomicUsize::new(0)),
        Arc::new(AtomicU16::new(200)),
    );
    let (root, runtime) = (checkout(&w), slow_runtime(&w, &endpoint).0);
    let call = || read(&root, &runtime, "PostToolBatch", json!({}));
    let (to, mut reader) = blocked();
    let mut launcher = launch(&root, &runtime, "PostToolBatch", json!({}), to);
    until_answered(&runtime);
    answer.store(200, Ordering::SeqCst);
    assert_eq!(call(), "");
    reader.read_to_end(&mut Vec::new()).unwrap();
    assert!(launcher.wait().unwrap().success());
    age(&runtime);
    answer.store(409, Ordering::SeqCst);
    let next = call();
    assert!(
        told(&next).is_some_and(|text| text.contains("HTTP 409")),
        "{next}"
    );
}

#[test]
fn a_late_reminder_does_not_replace_the_newer_list() {
    let (w, _stand, thread) = begun("codex", vec![]);
    super::super::bind_main(&w);
    let (root, runtime) = (checkout(&w), w.directory.path().join("run"));
    std::fs::create_dir(root.join(".git")).unwrap();
    let pre = |to| {
        let more = json!({"tool_name":"Read"});
        launch_as("codex", &root, &runtime, "PreToolUse", more, to)
    };
    let (to, mut reader) = blocked();
    let mut late = pre(to);
    until_answered(&runtime);
    let route = runtime.join("agent-company/replies").join(&thread);
    let aside = w.directory.path().join("aside");
    std::fs::rename(&route, &aside).unwrap();
    said(pre(Stdio::piped()));
    reader.read_to_end(&mut Vec::new()).unwrap();
    assert!(late.wait().unwrap().success());
    std::fs::rename(&aside, &route).unwrap();
    let back = said(pre(Stdio::piped()));
    assert!(back.contains("owed_replies"), "{back}");
}

#[test]
fn a_receipt_left_for_more_than_a_day_is_removed() {
    let (w, _stand, _thread) = begun("claude", vec![]);
    let (root, runtime) = (checkout(&w), refusing(&w));
    let receipts = runtime.join("agent-company/receipts");
    std::fs::create_dir_all(&receipts).unwrap();
    let left = std::fs::File::create(receipts.join("left")).unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(90_000);
    left.set_modified(old).unwrap();
    read(&root, &runtime, "PostToolBatch", json!({}));
    assert!(!receipts.join("left").exists());
}
