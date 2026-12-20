use super::*;

fn field_files(root: &Path) -> usize {
    fs::read_dir(root.join(".cache/agent-company/free-limit-observation"))
        .map(|rows| rows.count())
        .unwrap_or(0)
}

fn comments(f: &Fixture) -> Vec<Value> {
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
    assert!(body.contains("Preserved work on branch worker/w5-limit-"), "{body}");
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
    assert!(started.status.success(), "{}", String::from_utf8_lossy(&started.stderr));
    let record: Value =
        serde_json::from_slice(&fs::read(f.files.join("worker.json")).unwrap()).unwrap();
    assert_eq!(record["agent"], "opencode");
    assert_eq!(record["free_exhausted"], true, "{record}");
    assert_eq!(record["go_fallback"], true);
    fs::remove_file(f.files.join("agent")).unwrap();
    let mut entering = worker(&f.w, "%5", &["enter", "w6"]).env("HOME", &f.root).spawn().unwrap();
    let child = until("the Go-first child", || {
        let pid = fs::read_to_string(f.files.join("agent")).ok()?.parse::<u64>().ok()?;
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
    assert!(left[0]["body"].as_str().unwrap().contains("Go balance is exhausted"));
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
    assert!(started.status.success(), "{}", String::from_utf8_lossy(&started.stderr));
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
    assert!(left[0]["body"].as_str().unwrap().contains("Go was not enabled at entry"));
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
    assert!(stopped["says"].as_str().unwrap_or_default().contains("no exit was typed"), "{stopped}");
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
    assert!(says.contains("login no longer matches the start"), "{first}");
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
    let state: Value = serde_json::from_slice(&fs::read(f.files.join("free-limit.json")).unwrap()).unwrap();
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
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    git(&["commit", "--quiet", "--allow-empty", "-m", "loose work"]);
    let loose = git(&["rev-parse", "HEAD"]);
    let first = f.limit("free_limit", now_ms());
    assert!(first["says"].as_str().unwrap_or_default().contains("copy unsent text"));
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
    assert!(body.contains("Preserved work on branch worker/w5-limit-"), "{body}");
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
    assert!(started.status.success(), "{}", String::from_utf8_lossy(&started.stderr));
    let record: Value =
        serde_json::from_slice(&fs::read(next_files.join("worker.json")).unwrap()).unwrap();
    assert_eq!(record["agent"], "opencode");
    assert!(record["free_exhausted"].is_null(), "{record}");
}

fn private_close_requests(f:&Fixture)->usize {
    f.stand.posts(200).into_iter().filter(|r|r["key"]=="C-b"||r["text"]=="x").count()
}

#[test]
fn private_local_limit_with_a_draft_is_not_an_exit(){
    let mut f=setup();
    f.stand.mac(); f.register(); f.take();
    f.stand.draft("unsent words in composer");
    let _=f.limit("free_limit",now_ms());
    let req=private_close_requests(&f);
    let status=f.files.join("status").exists();
    let exit=f.files.join("exit").exists();
    let live=f.entering.try_wait().unwrap().is_none();
    f.stand.set(vec![]);
    let after=f.pass();
    let phase=f.w.show()["journal"]["tasks"][0]["state"]["phase"].clone();
    eprintln!("LOCAL close_parts={req} status={status} exit_mark={exit} real_fixture_child_live={live} after_missed_listing={} phase={phase}",after["act"]);
    assert!(req==0&&!exit&&!status&&live&&after["act"]!="release"&&phase=="running");
}

#[test]
fn private_staged_and_working_versions_both_survive(){
    let f=setup();
    f.stand.mac(); f.register(); f.take();
    let file=f.tree.join("draft.txt");
    fs::write(&file,"staged version\n").unwrap();
    assert!(Command::new("git").arg("-C").arg(&f.tree).args(["add","draft.txt"]).status().unwrap().success());
    fs::write(&file,"working version\n").unwrap();
    let _=f.limit("free_limit",now_ms());
    let saved=Command::new("git").arg("-C").arg(&f.tree).args(["show",":draft.txt"]).output().unwrap().stdout;
    let staged=saved==b"staged version\n";
    let working=fs::read(&file).unwrap()==b"working version\n";
    eprintln!("VERSIONS staged_retained={staged} working_retained={working} close_parts={}",private_close_requests(&f));
    assert!(staged&&working);
}

#[test]
fn private_replaced_provider_session_must_keep_its_pane(){
    let f=setup();
    f.stand.mac(); f.register(); f.take();
    let mut next=f.pane("working",json!({"finished_at":null}));
    next["session_id"]=json!("new-session");
    f.stand.set(vec![f.limit_pane("free_limit",now_ms())]);
    f.stand.then(vec![next]);
    let _=f.pass();
    let req=private_close_requests(&f);
    eprintln!("REPLACED close_parts={req} exit_mark={}",f.files.join("exit").exists());
    assert!(req==0&&!f.files.join("exit").exists());
}

fn private_agent_quit(f: &mut Fixture) {
    fs::write(f.root.join("stop-opencode"), "").unwrap();
    assert!(f.entering.wait().unwrap().success());
    fs::remove_file(f.root.join("stop-opencode")).unwrap();
    assert!(f.files.join("status").exists());
    f.stand.set(vec![]);
}

fn private_next_entry(case: &str) {
    let mut f = setup();
    f.stand.mac();
    f.register();
    f.take();
    if case=="positive" {
        fs::write(f.tree.join("carry.txt"),"resume me").unwrap();
    }
    let _ = f.limit("free_limit", now_ms());
    private_agent_quit(&mut f);
    let mut released = f.pass();
    if case=="positive" && released["act"]=="look" { released=f.pass(); }
    assert_eq!(released["act"],"release", "{released}");
    assert_eq!(f.w.show()["journal"]["tasks"][0]["state"]["phase"], "ready");
    assert_eq!(comments(&f).len(),1);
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
    assert!(started.status.success(), "{}", String::from_utf8_lossy(&started.stderr));
    let record: Value =
        serde_json::from_slice(&fs::read(f.files.join("worker.json")).unwrap()).unwrap();
    assert_eq!(record["agent"], "opencode");
    assert_eq!(record["free_exhausted"], true, "{record}");
    assert_eq!(record["go_fallback"], true);
    fs::remove_file(f.files.join("agent")).unwrap();

    let _ = fs::remove_file(f.tree.join(".worker/config"));
    let _ = fs::remove_file(f.files.join("status"));
    match case {
        "stale" => f.reset_quota(quota(ACCOUNT,"go",now_ms()-1_300_000,80.0,None)),
        "exhausted" => f.reset_quota(quota(ACCOUNT,"go",now_ms(),0.0,None)),
        "missing" => f.stand.quota_feed(|| None),
        "passed_reset" => f.reset_quota(quota(ACCOUNT,"go",now_ms(),80.0,Some(now_ms()/1000-10))),
        "partial" | "ambiguous" | "unavailable" | "month_empty" | "wrong" => {
            let mut feed=quota(ACCOUNT,"go",now_ms(),80.0,None);
            match case {
                "partial" => { feed["accounts"][0]["windows"].as_array_mut().unwrap().pop(); }
                "ambiguous" => {
                    let duplicate=feed["accounts"][0].clone();
                    feed["accounts"].as_array_mut().unwrap().push(duplicate);
                },
                "unavailable" => { feed["accounts"][0]["error"]=json!("missing read"); }
                "month_empty" => { feed["accounts"][0]["windows"][2]["remaining"]=json!(0); }
                "wrong" => { feed["accounts"][0]["id"]=json!("different"); }
                _ => unreachable!(),
            }
            f.reset_quota(feed);
        },
        "login" => {
            let db = rusqlite::Connection::open(f.root.join(".local/share/opencode/opencode.db")).unwrap();
            db.execute("UPDATE credential SET value=?1 WHERE integration_id='opencode-go' AND active=1",
             [json!({"type":"key","key":"synthetic-other"}).to_string()]).unwrap();
        },
        "positive" => f.reset_quota(quota(ACCOUNT,"go",now_ms(),85.0,None)),
        _ => panic!("unexpected fixture case")
    };
    let mut entering=worker(&f.w,"%5",&["enter","w6"]).env("HOME",&f.root).spawn().unwrap();
    until("outcome",|| (f.files.join("status").exists() || f.tree.join(".worker/config").exists()).then_some(()));
    let config = fs::read(f.tree.join(".worker/config")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).unwrap_or(Value::Null);
    fs::write(f.root.join("stop-opencode"),"").unwrap();
    let outcome=entering.wait().unwrap();
    let status=fs::read_to_string(f.files.join("status")).unwrap_or_default();
    let held = status.starts_with("not started: ");
    eprintln!("NEXT {case} paid={} free={} held={held}",config["model"]=="opencode-go/custom",config["model"]=="opencode/custom-free");
    if case=="positive" {
        assert!(outcome.success());
        let notes=comments(&f);
        let body=notes[0]["body"].as_str().unwrap();
        let saved=body.split(" at commit ").nth(1).and_then(|r|r.split(';').next()).unwrap();
        let present=Command::new("git").arg("-C").arg(&f.tree).args(["show",&format!("{saved}:carry.txt")]).output().unwrap().stdout==b"resume me";
        let loaded=fs::read(f.tree.join("carry.txt")).is_ok_and(|v|v==b"resume me");
        let in_prompt=fs::read_to_string(f.files.join("prompt.txt")).ok().is_some_and(|t|t.contains(saved)||t.contains("worker/w5-limit-"));
        eprintln!("RESUME commit_reachable={present} loaded_in_new_tree={loaded} prompt_mentions_ref={in_prompt}");
        assert!(present);
        assert_eq!(config,json!({"model":"opencode-go/custom","small_model":"opencode-go/custom","enabled_providers":["opencode-go"]}));
    } else {
        assert!(config.is_null() && held && !outcome.success());
    }
}
#[test] fn private_next_stale() { private_next_entry("stale") }
#[test] fn private_next_exhausted() { private_next_entry("exhausted") }
#[test] fn private_next_missing() { private_next_entry("missing") }
#[test] fn private_next_changed_login() { private_next_entry("login") }
#[test] fn private_next_fresh_positive() { private_next_entry("positive") }

#[test]
fn private_report_during_quota_read() {
    let mut f=setup();
    f.stand.mac(); f.register(); f.take();
    let v=f.w.show();
    let original=v["comments"].as_array().unwrap().iter().find(|c| c["thread"]==TASK).unwrap();
    f.w.apply("read","w5",json!({"operation":"acknowledge","thread":TASK,"comment":original["id"],"digest":original["source"]["snapshot"]}));
    let cmd=f.w.command("report","w5",json!({"operation":"report","task":TASK,"expected":f.w.basis_for(TASK),"sortie":v["journal"]["tasks"][0]["current_sortie"],"summary":"Reported and committed.","evidence":[{"reference":"fixture","observation":"Observed in fixture."}]}));
    let cmd=std::sync::Mutex::new(Some(cmd));
    f.stand.quota_feed(move || {
        if let Some(mut cmd)=cmd.lock().unwrap().take(){
            assert!(cmd.output().unwrap().status.success());
        }
        Some(quota(ACCOUNT,"go",now_ms(),90.0,None))
    });
    let _=f.limit("free_limit",now_ms());
    let v=f.w.show();
    let task=&v["journal"]["tasks"][0];
    let reported=task["reports"].as_array().unwrap().len();
    let close=private_close_requests(&f);
    let exit=f.files.join("exit").exists();
    let handed=comments(&f).iter().filter(|c|c["body"].as_str().is_some_and(|b| b.contains("handed"))).count();
    eprintln!("DURING_READ reports={reported} phase={} close_parts={close} exit_mark={exit} handoffs={handed}",task["state"]["phase"]);
    let count=comments(&f).len();
    assert!(reported==1 && close==0 && !exit && handed==0);
    private_agent_quit(&mut f);
    let end=private_release_after_report(&f);
    let after=f.w.show();
    let retained=after["journal"]["tasks"][0]["reports"]==task["reports"];
    eprintln!("REPORT_EXIT retained={retained} phase={} act={}",after["journal"]["tasks"][0]["state"]["phase"],end["act"]);
    assert!(retained && end["act"]=="release" && after["journal"]["tasks"][0]["state"]["phase"]=="reported");
    assert_eq!(comments(&f).len(),count);
}

#[test]
fn private_reread_saved_episode_after_retake(){
    let mut f=setup();
    f.stand.mac(); f.register(); f.take();
    let before=f.w.show()["journal"]["tasks"][0]["current_sortie"].clone();
    let _=f.limit("free_limit",now_ms());
    f.w.apply("revise-later",STARTER,json!({"operation":"revise","task":TASK,"expected":f.w.basis(),"title":"Later","requirements":"Changed work","consumer":"commander","reason":"updated"}));
    f.w.apply("take-again","w5",json!({"operation":"take","task":TASK,"expected":f.w.basis()}));
    let current=f.w.show()["journal"]["tasks"][0]["current_sortie"].clone();
    assert!(current.is_string() && current!=before);
    private_agent_quit(&mut f);
    let pass=f.pass();
    let v=f.w.show();
    let retained=v["journal"]["tasks"][0]["current_sortie"]==current;
    eprintln!("RETAKE retained={retained} act={} phase={}",pass["act"],v["journal"]["tasks"][0]["state"]["phase"]);
    assert!(retained && pass["act"]!="release");
}

#[test]
fn private_mixed_index_after_agent_quit(){
    let mut f=setup();
    f.stand.mac(); f.register(); f.take();
    let _=f.limit("free_limit",now_ms());
    let path=f.tree.join("stage-later.txt");
    fs::write(&path,"version one").unwrap();
    assert!(Command::new("git").arg("-C").arg(&f.tree).args(["add","stage-later.txt"]).status().unwrap().success());
    fs::write(&path,"version two").unwrap();
    private_agent_quit(&mut f);
    let next=f.pass();
    let saved=Command::new("git").arg("-C").arg(&f.tree).args(["show",":stage-later.txt"]).output().unwrap().stdout;
    let staged=saved==b"version one";
    let working=fs::read(&path).unwrap()==b"version two";
    let prompt=f.condition().is_some_and(|v|v.to_string().contains("staged"));
    eprintln!("LATE_STAGE act={} staged={staged} working={working} warning={prompt}",next["act"]);
    assert!(staged&&working&&next["act"]!="release"&&prompt);
}

#[test]
fn private_save_only_after_agent_quit_and_include_late_edits(){
    let mut f=setup();
    f.stand.mac(); f.register(); f.take();
    let path=f.tree.join("late.txt");
    fs::write(&path,"first").unwrap();
    let _=f.limit("free_limit",now_ms());
    let early=comments(&f).len();
    fs::write(&path,"latest").unwrap();
    private_agent_quit(&mut f);
    let pass=f.pass();
    let notes=comments(&f);
    let saved=notes.first().and_then(|v|v["body"].as_str()).and_then(|b|b.split(" at commit ").nth(1)).and_then(|r|r.split(';').next()).unwrap_or("HEAD");
    let late=Command::new("git").arg("-C").arg(&f.tree).args(["show",&format!("{saved}:late.txt")]).output().unwrap().stdout==b"latest";
    eprintln!("LATE_EDIT early_notes={early} final_notes={} late_saved={late} act={}",notes.len(),pass["act"]);
    assert!(late && early==0 && notes.len()==1 && pass["act"]=="look");
    assert_eq!(f.pass()["act"],"release");
    assert_eq!(comments(&f).len(),1);
}

#[test] fn private_next_passed_reset() { private_next_entry("passed_reset") }
#[test] fn private_next_partial() { private_next_entry("partial") }
#[test] fn private_next_ambiguous() { private_next_entry("ambiguous") }
#[test] fn private_next_unavailable() { private_next_entry("unavailable") }
#[test] fn private_next_month_empty() { private_next_entry("month_empty") }
#[test] fn private_next_wrong() { private_next_entry("wrong") }

#[test]
fn private_pretake_does_not_release_a_live_worker() {
    let mut f=setup();
    f.stand.mac();
    f.stand.set(vec![f.limit_pane("free_limit", now_ms())]);
    assert_eq!(f.pass()["act"],"register");
    f.stand.draft("u");
    let look=f.pass();
    let advice=look["says"].as_str().is_some_and(|s|s.contains("copy unsent text"));
    f.stand.set(vec![]);
    let missing=f.pass();
    let live=f.entering.try_wait().unwrap().is_none();
    eprintln!("PRETAKE advice={advice} live={live} missing_act={} close_parts={}",missing["act"],private_close_requests(&f));
    assert!(advice && live && missing["act"]=="look" && private_close_requests(&f)==0);
    private_agent_quit(&mut f);
    assert_eq!(f.pass()["act"],"release");
    assert_eq!(f.w.show()["journal"]["tasks"][0]["state"]["phase"],"ready");
}

#[test]
fn private_report_after_pending_stop_keeps_the_input_and_the_report() {
    let mut f=setup();
    f.stand.mac(); f.register(); f.take();
    let v=f.w.show();
    let original=v["comments"].as_array().unwrap().iter().find(|c| c["thread"]==TASK).unwrap();
    f.w.apply("read","w5",json!({"operation":"acknowledge","thread":TASK,"comment":original["id"],"digest":original["source"]["snapshot"]}));
    f.stand.draft("u");
    let _=f.limit("free_limit",now_ms());
    f.w.apply("report","w5",json!({"operation":"report","task":TASK,"expected":f.w.basis_for(TASK),"sortie":v["journal"]["tasks"][0]["current_sortie"],"summary":"Reported and committed.","evidence":[{"reference":"fixture","observation":"Observed."}]}));
    let reports=f.w.show()["journal"]["tasks"][0]["reports"].clone();
    let pending=f.pass();
    let close=private_close_requests(&f);
    eprintln!("AFTER_REPORT pending_act={} close_parts={close}",pending["act"]);
    assert!(pending["act"]=="look" && close==0 && !f.files.join("exit").exists());
    private_agent_quit(&mut f);
    let end=private_release_after_report(&f);
    let v=f.w.show();
    eprintln!("AFTER_REPORT end_act={} says={}",end["act"],end["says"]);
    assert!(end["act"]=="release" && v["journal"]["tasks"][0]["reports"]==reports && v["journal"]["tasks"][0]["state"]["phase"]=="reported");
}

fn private_release_after_report(f:&Fixture)->Value {
    let first=f.pass();
    eprintln!("REPORT_ACT standing={} says={}",first["standing"],first["says"]);
    if first["act"]=="look" && first["says"].as_str().is_some_and(|s|s.contains("Free-limit cleanup is busy")) {
        assert_eq!(f.w.show()["journal"]["tasks"][0]["state"]["phase"],"reported");
        f.pass()
    } else { first }
}
