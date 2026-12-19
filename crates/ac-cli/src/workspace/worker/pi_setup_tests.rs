use super::*;

#[test]
fn repeat_is_unchanged_and_local_drift_is_preserved() {
    let root = tempfile::tempdir().unwrap();
    let (first, backups) = install_at(root.path()).unwrap();
    assert_eq!(first.len(), FILES.len());
    assert!(backups.is_empty());
    let (second, backups) = install_at(root.path()).unwrap();
    assert!(second.is_empty());
    assert!(backups.is_empty());
    let (third, backups) = install_at(root.path()).unwrap();
    assert!(third.is_empty() && backups.is_empty());
    let agents = root.path().join("extensions/subagent/agents.ts");
    fs::write(&agents, "my local change").unwrap();
    let error = install_at(root.path()).err().unwrap().to_string();
    assert!(error.contains("Refused modified Pi file"));
    assert_eq!(fs::read_to_string(&agents).unwrap(), "my local change");
}

#[test]
fn foreign_file_is_preserved() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path().join("agents")).unwrap();
    fs::write(root.path().join("agents/worker.md"), "mine").unwrap();
    let error = install_at(root.path()).err().unwrap().to_string();
    assert!(error.contains("Refused modified Pi file"));
    assert_eq!(
        fs::read_to_string(root.path().join("agents/worker.md")).unwrap(),
        "mine"
    );
    assert!(!root.path().join("models.json").exists());
    assert!(!root.path().join(MANIFEST).exists());
}

#[test]
fn a_file_created_after_inspection_is_never_replaced() {
    let root = tempfile::tempdir().unwrap();
    let target = root.path().join("asset");
    let temp = temporary(&target, b"reviewed", &TEMP).unwrap();
    fs::write(&target, "someone else's file").unwrap();
    assert!(publish_new(&temp, &target).is_err());
    assert_eq!(fs::read_to_string(&target).unwrap(), "someone else's file");
    fs::remove_file(temp).unwrap();
}

#[test]
fn a_replacement_edit_after_inspection_is_restored() {
    let root = tempfile::tempdir().unwrap();
    let target = root.path().join("asset");
    fs::write(&target, "reviewed old file").unwrap();
    let inspected = digest(b"reviewed old file");
    fs::write(&target, "editor saved this").unwrap();
    let temp = temporary(&target, b"reviewed new file", &TEMP).unwrap();

    let error = publish_replacement(&temp, &target, &inspected)
        .unwrap_err()
        .to_string();
    assert!(error.contains("changed during installation"));
    assert_eq!(fs::read_to_string(&target).unwrap(), "editor saved this");
    fs::remove_file(temp).unwrap();
}

#[test]
fn a_validated_replacement_remains_recoverable() {
    use std::io::{Seek, SeekFrom, Write};

    let root = tempfile::tempdir().unwrap();
    let target = root.path().join("asset");
    fs::write(&target, "reviewed old file").unwrap();
    let mut editor = fs::OpenOptions::new().write(true).open(&target).unwrap();
    let temp = temporary(&target, b"reviewed new file", &TEMP).unwrap();
    let backup = publish_replacement(&temp, &target, &digest(b"reviewed old file")).unwrap();
    assert_eq!(fs::read_to_string(&target).unwrap(), "reviewed new file");
    editor.seek(SeekFrom::Start(0)).unwrap();
    editor.write_all(b"editor saved edit").unwrap();
    editor.sync_all().unwrap();
    assert_eq!(
        fs::read_to_string(backup.join("file")).unwrap(),
        "editor saved edit"
    );
}

#[test]
fn concurrent_installers_serialize_publication() {
    let root = tempfile::tempdir().unwrap();
    let first = root.path().to_owned();
    let second = root.path().to_owned();
    let left = std::thread::spawn(move || install_at(&first).unwrap().0);
    let right = std::thread::spawn(move || install_at(&second).unwrap().0);
    let changed = left.join().unwrap().len() + right.join().unwrap().len();
    assert_eq!(changed, FILES.len());
}

#[test]
fn pi_session_directory_is_before_the_prompt() {
    let root = tempfile::tempdir().unwrap();
    let mut argv: Vec<std::ffi::OsString> = ["pi", "prompt"].map(Into::into).to_vec();
    add_session_dir(&mut argv, root.path());
    assert_eq!(argv[1], "--session-dir");
    assert_eq!(argv[2], root.path().join("sessions"));
    assert_eq!(argv[3], "prompt");
}

#[cfg(unix)]
#[test]
fn verification_uses_the_bound_executable() {
    use std::os::unix::fs::PermissionsExt;

    let root = tempfile::tempdir().unwrap();
    install_at(root.path()).unwrap();
    let executable = root.path().join("bound-pi");
    let fixture = |version: &str| ["#!", "/bin/sh\nprintf '", version, "\\n'\n"].concat();
    fs::write(&executable, fixture("1.10.0")).unwrap();
    let mut permissions = fs::metadata(&executable).unwrap().permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&executable, permissions).unwrap();

    verify(root.path(), &executable).unwrap();
    fs::write(&executable, fixture("1.11.0")).unwrap();
    assert!(
        verify(root.path(), &executable)
            .unwrap_err()
            .to_string()
            .contains("1.10.0")
    );
    assert!(
        verify(root.path(), Path::new("/missing/pi"))
            .unwrap_err()
            .to_string()
            .contains("Pi is not installed")
    );
}

#[test]
fn subagent_results_are_bounded_before_they_reach_parent_context() {
    let extension = FILES
        .iter()
        .find(|(path, _)| *path == "extensions/subagent/index.ts")
        .unwrap()
        .1;

    assert!(extension.contains("const CHILD_OUTPUT_CAP = 16 * 1024;"));
    assert!(extension.contains("function truncateUtf8Prefix"));
    assert!(extension.contains("function displayParallelAgent"));
    assert!(extension.contains("function displayParallelStatus"));
    assert!(extension.contains("displayParallelAgent(r.agent, index)"));
    assert!(extension.contains("displayParallelStatus(r)"));
    assert!(extension.contains("truncateHead(output, {"));
    assert!(extension.contains("maxBytes: CHILD_OUTPUT_CAP"));
    assert!(extension.contains("const fallback = body.content"));
    assert!(extension.contains("formatParallelText(results)"));
    assert!(extension.contains("const statusBlock ="));
    assert!(
        extension.contains(
            "const remainingBytes = CHILD_OUTPUT_CAP - Buffer.byteLength(prefix, \"utf8\")"
        )
    );
    assert!(extension.contains("truncateUtf8Prefix(body, Math.max(0, remainingBytes))"));
    assert!(extension.contains("`${prefix}${truncated.text}\\n\\n${notice}`"));
    assert!(!extension.contains("PER_TASK_OUTPUT_CAP"));
}
