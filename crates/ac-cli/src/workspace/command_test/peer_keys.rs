use super::*;

pub(super) fn refused(w: &Workspace, name: &str, request: Value) -> String {
    let out = host(w, name, &request).wait_with_output().unwrap();
    assert!(!out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn a_bad_main_credential_names_the_command_that_creates_it() {
    let w = controller(&["peer-b"], &[]);
    let path = w.credential(MAIN);
    let store = w.store.canonicalize().unwrap();
    let create = format!("`ac workspace key {} {MAIN}`", store.display());
    for (content, says) in [(None, "does not exist"), (Some("someone:else"), "move it aside")] {
        fs::remove_file(&path).unwrap_or_default();
        if let Some(content) = content {
            fs::write(&path, content).unwrap();
        }
        let error = refused(&w, "peer-b", discover("peer-b"));
        assert!(error.contains(says) && error.contains(&create), "{error}");
    }
}

#[test]
fn a_forced_command_installed_with_a_key_still_works_and_never_reads_it() {
    let w = controller(&["peer-b"], &[]);
    switch(&w, "on", true, &[], 0);
    let mut old = host_command(&w, "peer-b");
    old.insert(old.len() - 2, "/no/such/former-main.key".into());
    let mut child = Command::new(&old[0])
        .args(&old[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let request = discover("peer-b").to_string();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(request.as_bytes())
        .unwrap();
    assert_eq!(success(child.wait_with_output().unwrap())["act"], "offers");
}
