use super::*;

fn report(w: &Workspace, address: &str, token: &Path, main: &str, owner: Option<&str>) -> Value {
    let ac = env!("CARGO_BIN_EXE_ac");
    let checks = w.directory.path().join("checks.json");
    fs::write(
        &checks,
        json!({"every_seconds":60,"valid_seconds":300,"unknown_seconds":60,"settle_seconds":60,
        "checks":[{"subject":"Connector","owner":owner,"notify_main_if_unowned":true,
        "command":[ac,"workspace","mcp-check",address,token,main]}]})
        .to_string(),
    )
    .unwrap();

    let out = Command::new(ac)
        .args(["workspace", "watch", &w.endpoint])
        .arg(w.credential("worker-a"))
        .arg(&checks)
        .arg("--once")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    w.show()["conditions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["subject"] == "Connector")
        .unwrap()
        .clone()
}

#[test]
fn watch_confirms_the_connected_read_after_a_tool_error() {
    let w = Workspace::new();
    let main = start(&w);
    w.apply("context", "worker-a", frame(&w, &main));
    create_work(&w, &main);
    let token = w.directory.path().join("watch.token");
    let served = serve(&w, &token, &main, "read");
    let address = served
        .url
        .trim_start_matches("http://")
        .trim_end_matches("/mcp");
    let watch = || report(&w, address, &token, &main, None);
    let key = w.credential("worker-b");
    let saved = fs::read(&key).unwrap();
    fs::write(&key, "invalid").unwrap();
    let failure = watch();
    assert_eq!(failure["level"], "attention");
    assert!(
        failure["summary"].as_str().unwrap().contains("tool error"),
        "{failure}"
    );
    assert!(
        w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["body"].as_str().unwrap().contains("tool error"))
    );
    fs::write(&key, saved).unwrap();
    assert_eq!(watch()["level"], "ok");
    let (_, text) = call(
        &served.url,
        &fs::read_to_string(token).unwrap(),
        "status",
        json!({}),
    );
    let status: Value = serde_json::from_str(&text).unwrap();
    for field in ["frames", "interpretations"] {
        assert_eq!(status[field], w.show()[field]);
        assert!(!status[field].as_array().unwrap().is_empty());
    }
}

#[test]
fn a_starting_listener_leaves_the_owner_notice_for_the_confirmed_fault() {
    let w = Workspace::new();
    let main = start(&w);
    let owner = crate::duty::conversation(&w, "owner", "worker-b");
    let token = w.directory.path().join("watch.token");
    let first = serve(&w, &token, &main, "read");
    let address = first
        .url
        .trim_start_matches("http://")
        .trim_end_matches("/mcp")
        .to_owned();
    drop(first);
    let watch = || report(&w, &address, &token, &main, Some("worker-b"));
    let posts = || crate::duty::posts_by(&w, "worker-a");
    let start = watch();
    assert_eq!(start["level"], "unknown");
    assert!(start["occurrence"].is_null() && posts().is_empty());

    let ac = Path::new(env!("CARGO_BIN_EXE_ac"));
    let copy = w.directory.path().join("previous-ac");
    crate::fixture::executable::install(ac, &copy);
    let reopen = || entry(&w, &address, &token, "worker-b", &main, "read");
    let mut old = Command::new(&copy);
    old.args(reopen().get_args())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let different = launch(old);
    let fault = watch();
    assert_eq!(fault["level"], "attention");
    assert!(
        fault["summary"]
            .as_str()
            .unwrap()
            .contains("executable differs")
    );
    assert_eq!(watch()["occurrence"]["id"], fault["occurrence"]["id"]);
    let notes = posts();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0]["thread"], owner);
    let text = notes[0]["body"].as_str().unwrap();
    assert!(text.contains("executable differs") && text.contains("runtime/current"));

    drop(different);
    let fixed = launch(reopen());
    let fresh = watch();
    assert_eq!(fresh["level"], "ok");
    assert!(
        fresh["summary"]
            .as_str()
            .unwrap()
            .contains("Remote client unverified")
    );
    assert_eq!(fresh["occurrence"]["id"], fault["occurrence"]["id"]);
    let age = || crate::duty::age_first_report(&w, 70, [300, 60, 60]);
    age();
    let settled = watch();
    assert_eq!(settled["level"], "ok");
    assert!(settled["occurrence"].is_null());
    assert_eq!(posts().len(), 1);

    drop(fixed);
    assert_eq!(watch()["level"], "unknown");
    age();
    assert!(watch()["occurrence"].is_object());
    assert_eq!(watch()["level"], "unknown");
    let notes = posts();
    assert_eq!(notes.len(), 2);
    assert_eq!(notes[1]["thread"], owner);
    assert!(notes[1]["body"].as_str().unwrap().contains("startup log"));

    let different = launch({
        let mut command = Command::new(&copy);
        command
            .args(reopen().get_args())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    });
    assert_eq!(watch()["level"], "attention");
    assert_eq!(watch()["level"], "attention");
    let notes = posts();
    assert_eq!(notes.len(), 3);
    assert_eq!(notes[2]["thread"], owner);
    assert!(
        notes[2]["body"]
            .as_str()
            .unwrap()
            .contains("executable differs")
    );
    drop(different);
    let restored_bridge = launch(reopen());
    let credential = w.credential("worker-b");
    let saved_credential = fs::read(&credential).unwrap();
    fs::write(&credential, "invalid").unwrap();
    assert_eq!(watch()["level"], "attention");
    assert_eq!(watch()["level"], "attention");
    let notes = posts();
    assert_eq!(notes.len(), 4);
    assert_eq!(notes[3]["thread"], owner);
    assert!(notes[3]["body"].as_str().unwrap().contains("tool error"));
    fs::write(credential, saved_credential).unwrap();
    drop(restored_bridge);
}

#[path = "mcp_old_controller.rs"]
mod old_controller;

#[test]
fn an_installed_executable_starts_while_other_threads_start_children() {
    let directory = tempfile::tempdir().unwrap();
    let body = fs::read("/usr/bin/true").unwrap();
    let ended = std::sync::atomic::AtomicBool::new(false);
    let ended = &ended;
    let starts: Vec<_> = std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(move || {
                while !ended.load(std::sync::atomic::Ordering::Relaxed) {
                    Command::new("true").status().unwrap();
                }
            });
        }
        let starts = (0..100).map(|at| {
            let copy = directory.path().join(at.to_string());
            if at % 2 == 0 {
                crate::fixture::executable::install("/usr/bin/true", &copy);
            } else {
                crate::fixture::executable::script(&copy, &body);
            }
            Command::new(copy).status().map(|status| status.success())
        });
        let starts = starts.collect();
        ended.store(true, std::sync::atomic::Ordering::Relaxed);
        starts
    });
    let failed: Vec<_> = starts
        .iter()
        .filter(|start| !matches!(start, Ok(true)))
        .collect();
    assert!(failed.is_empty(), "{failed:?}");
}

#[test]
fn a_test_makes_an_executable_only_through_the_shared_helper() {
    let mut folders =
        vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src/workspace/command_test")];
    let mode = concat!("from_mode(0o", "755)");
    let copy = concat!("fs::copy(env!(\"CARGO_BIN", "_EXE");
    let mut made = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let text = fs::read_to_string(&path).unwrap_or_default();
            let found = text
                .lines()
                .filter(|line| line.contains(mode) || line.contains(copy));
            made.extend(found.map(|line| line.trim().to_owned()));
        }
    }
    let folder = [format!(
        "fs::set_permissions(&keys, PermissionsExt::{mode}).unwrap();"
    )];
    assert_eq!(
        made, folder,
        "use testing/executable.rs to start what a test wrote"
    );
}
