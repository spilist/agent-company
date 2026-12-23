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
fn watch_tells_the_owner_a_lasting_missing_listener_and_then_each_new_fault_once() {
    let w = Workspace::new();
    let main = start(&w);
    let owner = crate::duty::conversation(&w, "owner", "worker-b");
    w.apply("context", "worker-a", frame(&w, &main));
    create_work(&w, &main);
    let token = w.directory.path().join("watch.token");
    let first = serve(&w, &token, &main, "read");
    let address = first.url.replace("http://", "").replace("/mcp", "");
    drop(first);
    let watch = || report(&w, &address, &token, &main, Some("worker-b"));
    let told = |count: usize, says: &[&str]| {
        let notes = crate::duty::posts_by(&w, "worker-a");
        assert_eq!(notes.len(), count, "{notes:?}");
        let note = notes.last().unwrap();
        let body = note["body"].as_str().unwrap();
        assert!(says.iter().all(|word| body.contains(word)), "{body}");
        assert_eq!(note["thread"], owner);
    };
    let starting = watch();
    assert_eq!(starting["level"], "unknown");
    assert!(starting["occurrence"].is_null());
    assert!(crate::duty::posts_by(&w, "worker-a").is_empty());
    crate::duty::age_first_report(&w, 70, [300, 60, 60]);
    assert!(watch()["occurrence"].is_object());
    told(1, &["startup log"]);
    assert_eq!(watch()["level"], "unknown");
    told(1, &["startup log"]);

    let copy = w.directory.path().join("previous-ac");
    crate::fixture::executable::install(env!("CARGO_BIN_EXE_ac"), &copy);
    let current = entry(&w, &address, &token, "worker-b", &main, "read");
    let mut previous = Command::new(&copy);
    previous
        .args(current.get_args())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let different = launch(previous);
    for _ in 0..2 {
        assert_eq!(watch()["level"], "attention");
        told(2, &["executable differs", "runtime/current"]);
    }
    drop(different);
    let served = launch(current);
    let key = w.credential("worker-b");
    let saved = fs::read(&key).unwrap();
    fs::write(&key, "invalid").unwrap();
    assert_eq!(watch()["level"], "attention");
    told(3, &["tool error"]);
    fs::write(&key, saved).unwrap();
    let fresh = watch();
    assert_eq!(fresh["level"], "ok");
    let summary = fresh["summary"].as_str().unwrap();
    assert!(summary.contains("Remote client unverified"), "{summary}");
    let bearer = fs::read_to_string(&token).unwrap();
    let (_, text) = call(&served.url, &bearer, "status", json!({}));
    let status: Value = serde_json::from_str(&text).unwrap();
    for field in ["frames", "interpretations"] {
        assert_eq!(status[field], w.show()[field]);
        assert!(!status[field].as_array().unwrap().is_empty());
    }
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
