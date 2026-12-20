use super::stop::private_agent_quit;
use super::*;

fn field_files(root: &Path) -> usize {
    fs::read_dir(root.join(".cache/agent-company/free-limit-observation"))
        .map(|rows| rows.count())
        .unwrap_or(0)
}

pub(super) fn comments(f: &Fixture) -> Vec<Value> {
    f.w.show()["comments"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|comment| comment["actor"] == "w5")
        .collect()
}

#[test]
fn a_mac_free_limit_stops_preserves_the_field_reading_and_the_next_start_uses_go_first() {
    let mut f = setup();
    f.stand.mac();
    f.register();
    f.take();
    fs::write(f.tree.join("dirty.txt"), "preserved work\n").unwrap();
    let first = f.limit("free_limit", now_ms());
    let says = first["says"].as_str().unwrap_or_default();
    assert!(says.contains("Go-first start"), "{first}");
    assert_eq!(f.model_posts().len(), 0, "mac must not post a model switch");
    assert_eq!(field_files(&f.root), 1, "field reading is device-local");
    assert!(comments(&f).is_empty());
    assert!(!f.files.join("exit").exists());
    private_agent_quit(&mut f);
    assert_eq!(f.pass()["act"], "look");
    let left = comments(&f);
    assert_eq!(left.len(), 1, "{left:?}");
    let body = left[0]["body"].as_str().unwrap();
    assert!(body.contains("Go-first start"), "{body}");
    assert!(
        body.contains("Preserved work on branch worker/w5-limit-"),
        "{body}"
    );
    let commit = body
        .split(" at commit ")
        .nth(1)
        .and_then(|rest| rest.split(';').next())
        .unwrap()
        .to_owned();
    assert_eq!(
        String::from_utf8_lossy(
            &Command::new("git")
                .arg("-C")
                .arg(&f.tree)
                .args(["show", &format!("{commit}:dirty.txt")])
                .output()
                .unwrap()
                .stdout
        )
        .trim(),
        "preserved work"
    );
    f.stand.set(vec![]);
    let released = f.pass();
    assert_eq!(released["act"], "release", "{released}");
    assert!(f.condition().is_none());
    assert_eq!(f.w.show()["journal"]["tasks"][0]["state"]["phase"], "ready");
    assert_eq!(comments(&f).len(), 1, "the comment is published once");
    assert_eq!(field_files(&f.root), 1);

    f.stand.mac();
    f.stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"session_id":null,"pid":77,"started":5,"cwd":f.tree}),
    )]);
    let (stand2, files2, tree2) = (f.stand.clone(), f.files.clone(), f.tree.clone());
    f.stand.on_create(move || {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            let _ = fs::write(files2.join("agent"), "123");
            stand2.set(vec![pane(
                "%5",
                "opencode",
                "native-free",
                "working",
                json!({"pid":123,"started":6,"cwd":tree2,"task":{"finished_at":null},"delivery":"prompt"}),
            )]);
        });
    });
    let store = f.w.store.to_str().unwrap().to_owned();
    let key = f.w.credential(STARTER).to_str().unwrap().to_owned();
    let started = worker(
        &f.w,
        "",
        &["start", &store, &f.w.endpoint, &key, "w6", TASK, "%1"],
    )
    .env("HOME", &f.root)
    .env("AC_WORKER_MODEL_OPENCODE", "opencode-go/custom")
    .env("AC_WORKER_FREE_MODEL_OPENCODE", "opencode/custom-free")
    .output()
    .unwrap();
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    let record: Value =
        serde_json::from_slice(&fs::read(f.files.join("worker.json")).unwrap()).unwrap();
    assert_eq!(record["agent"], "opencode");
    assert_eq!(record["free_exhausted"], true, "{record}");
    assert_eq!(record["go_fallback"], true);
    fs::remove_file(f.files.join("agent")).unwrap();
    let mut entering = worker(&f.w, "%5", &["enter", "w6"])
        .env("HOME", &f.root)
        .spawn()
        .unwrap();
    let child = until("the Go-first child", || {
        let pid = fs::read_to_string(f.files.join("agent"))
            .ok()?
            .parse::<u64>()
            .ok()?;
        (pid != 123).then_some(pid)
    });
    assert!(child > 0);
    until("the Go-first configuration", || {
        fs::read(f.tree.join(".worker/config")).ok().map(|_| ())
    });
    let config: Value =
        serde_json::from_slice(&fs::read(f.tree.join(".worker/config")).unwrap()).unwrap();
    assert_eq!(
        config,
        json!({"model":"opencode-go/custom","small_model":"opencode-go/custom","enabled_providers":["opencode-go"]})
    );
    fs::write(f.root.join("stop-opencode"), "").unwrap();
    let _ = entering.wait();
}

#[test]
fn a_mac_negative_or_unconfirmed_start_stops_without_spend_and_selects_another_worker() {
    let mut f = setup();
    f.stand.mac();
    f.reset_quota(quota(ACCOUNT, "go", now_ms(), 0.0, None));
    f.register();
    f.take();
    let first = f.limit("free_limit", now_ms());
    let says = first["says"].as_str().unwrap_or_default();
    assert!(says.contains("Go balance is exhausted"), "{first}");
    assert!(comments(&f).is_empty());
    assert!(!f.files.join("exit").exists());
    private_agent_quit(&mut f);
    let released = f.pass();
    assert_eq!(released["act"], "release", "{released}");
    let left = comments(&f);
    assert_eq!(left.len(), 1);
    assert!(
        left[0]["body"]
            .as_str()
            .unwrap()
            .contains("Go balance is exhausted")
    );
    assert!(f.model_posts().is_empty());
    assert_eq!(f.w.show()["journal"]["tasks"][0]["state"]["phase"], "ready");

    let bin = f.root.join("bin/codex");
    fs::write(&bin, concat!("#!", "/bin/sh\nexit 7\n")).unwrap();
    fs::set_permissions(&bin, PermissionsExt::from_mode(0o755)).unwrap();
    f.stand.extensions(vec![
        json!({"id":"codex","kind":"agent","builtin":true,"enabled":true,"missing_requires":[]}),
        json!({"id":"opencode","kind":"agent","builtin":true,"enabled":true,"missing_requires":[]}),
    ]);
    let now = now_ms();
    f.stand.quotas(json!({"accounts":[
        {"id":ACCOUNT,"provider":"go","updated_at":now,"windows":[{"label":"5h","remaining":0},{"label":"7d","remaining":90},{"label":"month","remaining":90}]},
        {"id":"codex:1a40d318853e04e906f7","provider":"codex","updated_at":now,"windows":[{"remaining":80}]}
    ]}));
    let slot_dir = f.tree.parent().unwrap().to_path_buf();
    f.stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"session_id":null,"pid":77,"started":5,"cwd":slot_dir}),
    )]);
    let (stand2, files2, slot2) = (f.stand.clone(), f.files.clone(), slot_dir);
    f.stand.on_create(move || {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            let _ = fs::write(files2.join("agent"), "456");
            stand2.set(vec![pane(
                "%5",
                "codex",
                "native-codex",
                "working",
                json!({"pid":456,"started":6,"cwd":slot2,"task":{"finished_at":null}}),
            )]);
        });
    });
    let store = f.w.store.to_str().unwrap().to_owned();
    let key = f.w.credential(STARTER).to_str().unwrap().to_owned();
    let started = worker(
        &f.w,
        "",
        &["start", &store, &f.w.endpoint, &key, "w6", TASK, "%1"],
    )
    .env("HOME", &f.root)
    .env("AC_WORKER_MODEL_OPENCODE", "opencode-go/custom")
    .env("AC_WORKER_FREE_MODEL_OPENCODE", "opencode/custom-free")
    .output()
    .unwrap();
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    let record: Value =
        serde_json::from_slice(&fs::read(f.files.join("worker.json")).unwrap()).unwrap();
    assert_eq!(record["agent"], "codex", "{record}");
    assert_eq!(f.model_posts().len(), 0);
}

#[test]
fn a_mac_entry_without_go_permission_still_stops_with_a_public_reason() {
    let mut f = setup_with(false, true, false);
    f.stand.mac();
    f.reset_quota(quota(ACCOUNT, "go", now_ms(), 70.0, None));
    f.register();
    f.take();
    let first = f.limit("free_limit", now_ms());
    let says = first["says"].as_str().unwrap_or_default();
    assert!(says.contains("Go was not enabled at entry"), "{first}");
    assert!(f.model_posts().is_empty());
    assert!(comments(&f).is_empty());
    assert!(!f.files.join("exit").exists());
    private_agent_quit(&mut f);
    let released = f.pass();
    assert_eq!(released["act"], "release", "{released}");
    let left = comments(&f);
    assert_eq!(left.len(), 1);
    assert!(
        left[0]["body"]
            .as_str()
            .unwrap()
            .contains("Go was not enabled at entry")
    );
}

#[test]
fn a_mac_pretake_free_limit_stops_and_releases_for_a_supported_start() {
    let mut f = setup();
    f.stand.mac();
    f.reset_quota(quota(ACCOUNT, "go", now_ms(), 70.0, None));
    f.stand.set(vec![f.limit_pane("free_limit", now_ms())]);
    assert_eq!(f.pass()["act"], "register");
    let stopped = f.pass();
    assert_eq!(stopped["standing"], "finished", "{stopped}");
    assert!(
        stopped["says"]
            .as_str()
            .unwrap_or_default()
            .contains("no exit was typed"),
        "{stopped}"
    );
    assert!(f.model_posts().is_empty());
    assert!(comments(&f).is_empty());
    assert!(!f.files.join("exit").exists());
    private_agent_quit(&mut f);
    let released = f.pass();
    assert_eq!(released["act"], "release", "{released}");
    assert_eq!(comments(&f).len(), 1);
    assert_eq!(field_files(&f.root), 1);
    assert_eq!(f.w.show()["journal"]["tasks"][0]["state"]["phase"], "ready");
}

#[test]
fn a_mac_changed_login_stops_without_recording_or_spending() {
    let mut f = setup();
    f.stand.mac();
    f.register();
    f.take();
    let db = rusqlite::Connection::open(f.root.join(".local/share/opencode/opencode.db")).unwrap();
    db.execute(
        "UPDATE credential SET value=?1 WHERE integration_id='opencode-go' AND active=1",
        [json!({"type":"key","key":"another"}).to_string()],
    )
    .unwrap();
    let first = f.limit("free_limit", now_ms());
    let says = first["says"].as_str().unwrap_or_default();
    assert!(
        says.contains("login no longer matches the start"),
        "{first}"
    );
    assert!(f.model_posts().is_empty());
    assert_eq!(field_files(&f.root), 0);
    assert!(comments(&f).is_empty());
    assert!(!f.files.join("exit").exists());
    private_agent_quit(&mut f);
    let released = f.pass();
    assert_eq!(released["act"], "release", "{released}");
    assert_eq!(comments(&f).len(), 1);
}

#[test]
fn a_mac_stopping_state_with_an_absent_pane_completes_before_release() {
    let mut f = setup();
    f.stand.mac();
    f.register();
    f.take();
    f.limit("free_limit", now_ms());
    f.stand.set(vec![]);
    let first = f.pass();
    assert_eq!(first["act"], "look", "{first}");
    let state: Value =
        serde_json::from_slice(&fs::read(f.files.join("free-limit.json")).unwrap()).unwrap();
    assert_eq!(state["state"], "stopping");
    assert!(!f.files.join("exit").exists());
    assert!(comments(&f).is_empty());
    private_agent_quit(&mut f);
    let released = f.pass();
    assert_eq!(released["act"], "release", "{released}");
    assert_eq!(f.w.show()["journal"]["tasks"][0]["state"]["phase"], "ready");
    assert_eq!(comments(&f).len(), 1);
}

#[test]
fn a_mac_unreferenced_commit_is_preserved_on_a_named_branch() {
    let mut f = setup();
    f.stand.mac();
    f.register();
    f.take();
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .arg("-C")
            .arg(&f.tree)
            .args(["-c", "user.name=F", "-c", "user.email=ac@localhost"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    git(&["commit", "--quiet", "--allow-empty", "-m", "loose work"]);
    let loose = git(&["rev-parse", "HEAD"]);
    let first = f.limit("free_limit", now_ms());
    assert!(
        first["says"]
            .as_str()
            .unwrap_or_default()
            .contains("copy unsent text")
    );
    assert!(comments(&f).is_empty());
    private_agent_quit(&mut f);
    let first = f.pass();
    if first["act"] == "look" {
        assert_eq!(f.pass()["act"], "release");
    } else {
        assert_eq!(first["act"], "release");
    }
    let left = comments(&f);
    assert_eq!(left.len(), 1);
    let body = left[0]["body"].as_str().unwrap();
    assert!(body.contains(&loose), "{body}");
    assert!(
        body.contains("Preserved work on branch worker/w5-limit-"),
        "{body}"
    );
}

#[test]
fn a_mac_field_record_for_another_account_cannot_start_this_login_on_go() {
    let f = setup();
    f.stand.mac();
    let old: ac_agents::account::Binding = serde_json::from_value(json!({
        "agent":"opencode","account":"go:old-account","home":f.root,"opencode_db":true
    }))
    .unwrap();
    assert!(old.record_free_exhausted(now_ms(), "old-session", 0, "old-episode"));
    let next_tree = f.root.join("slots/2/tree");
    let next_files = next_tree.join(".worker/.ac");
    f.stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"session_id":null,"pid":77,"started":5,"cwd":next_tree}),
    )]);
    let (stand2, files2, tree2) = (f.stand.clone(), next_files.clone(), next_tree.clone());
    f.stand.on_create(move || {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            let _ = fs::write(files2.join("agent"), "123");
            stand2.set(vec![pane(
                "%5",
                "opencode",
                "native-free",
                "working",
                json!({"pid":123,"started":6,"cwd":tree2,"task":{"finished_at":null},"delivery":"prompt"}),
            )]);
        });
    });
    let store = f.w.store.to_str().unwrap().to_owned();
    let key = f.w.credential(STARTER).to_str().unwrap().to_owned();
    let started = worker(
        &f.w,
        "",
        &["start", &store, &f.w.endpoint, &key, "w6", TASK, "%1"],
    )
    .env("HOME", &f.root)
    .env("AC_WORKER_MODEL_OPENCODE", "opencode-go/custom")
    .env("AC_WORKER_FREE_MODEL_OPENCODE", "opencode/custom-free")
    .output()
    .unwrap();
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    let record: Value =
        serde_json::from_slice(&fs::read(next_files.join("worker.json")).unwrap()).unwrap();
    assert_eq!(record["agent"], "opencode");
    assert!(record["free_exhausted"].is_null(), "{record}");
}
