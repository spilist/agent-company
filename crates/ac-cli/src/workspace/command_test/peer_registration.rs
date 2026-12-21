use super::*;

#[test]
fn lost_finish_while_new_shell_holds_a_checkout_subdirectory() {
    let w = controller(&["fixture"], &[]);
    let p = Peer::new(&w);
    p.capacity.set("1");
    switch(&w, "enabled", true, &["opencode"], 0);
    let owners = launched(&w, &p, 1);
    let (name, task) = &owners[0];
    let tree = registered_slot(&p, name);
    retire::report(&w, name, task);
    p.stand.set(vec![current(&p, 1, true)]);
    let stop = p.step(&w);
    assert_eq!(entry(&stop, name)["act"], "exit");
    fs::write(tree.join(".worker/.ac/status"), "0").unwrap();
    fs::write(p.root.join("drop-finish"), "").unwrap();
    p.stand.set(vec![]);
    let lost = completed(&p, &w);
    assert_eq!(entry(&lost, name)["act"], "look");
    assert_eq!(ledger(&w)[0].2, "finished");
    assert!(tree.join(".worker/.ac/finish").is_file());
    assert_eq!(slots(&p).len(), 1);
    let sub = tree.join("src");
    fs::create_dir_all(&sub).unwrap();
    p.stand.set(vec![pane(
        "%25",
        "shell",
        "",
        "running",
        json!({"pid":492,"started":11,"cwd":sub}),
    )]);
    let retry = completed(&p, &w);
    assert_eq!(entry(&retry, name)["act"], "look");
    let remain = slots(&p).len();

    assert_eq!(remain, 1, "retry released an occupied checkout");
}
#[test]
fn interrupted_real_registration_before_local_commit() {
    let w = controller(&["fixture"], &["second"]);
    switch(&w, "enabled", true, &[], 0);
    let q = with_held(&[], 2);
    let list = answer(&w, "fixture", q.clone());
    let r = answer(&w, "fixture", nominate(q.clone(), &list["offers"][0]));
    let name = r["name"].as_str().unwrap();
    let db = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).unwrap();
    db.execute_batch("CREATE TRIGGER trial_abort BEFORE UPDATE ON peer_starts WHEN NEW.state='registered' BEGIN SELECT RAISE(FAIL,'fixture interrupted ledger write'); END;").unwrap();
    let register =
        json!({"op":"register","name":name,"agent":"codex","provider_session":"interrupted-real"});
    let failed = host(&w, "fixture", &register).wait_with_output().unwrap();
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("fixture interrupted ledger write"));
    db.execute_batch("DROP TRIGGER trial_abort;").unwrap();
    assert_eq!(ledger(&w)[0].2, "reserved");
    let granted = |v: &Value| {
        v["grants"]
            .as_array()
            .unwrap()
            .iter()
            .any(|g| g["id"] == format!("{name}-grant") && g["revoked_at"].is_null())
    };
    assert!(granted(&w.show()));
    assert_eq!(thread(&w.show(), TASK)["session"], name);
    let result = answer(&w, "fixture", q);
    assert_eq!(result["act"], "offers");
    let view = w.show();
    let state = ledger(&w)[0].2.clone();
    let routed = thread(&view, TASK)["session"] == name;

    assert!(
        state != "finished" || (!granted(&view) && !routed),
        "lost local slot turned an assigned, authorized worker into completed evidence"
    );
    let finish = answer(
        &w,
        "fixture",
        json!({"op":"finish","name":name,"gone":true}),
    );
    assert_eq!(finish["act"], "finished");
    let view = w.show();
    assert!(!granted(&view));
    assert_ne!(thread(&view, TASK)["session"], name);
    assert_eq!(ledger(&w)[0].2, "finished");
}

#[test]
fn main_absence_disallows_start_and_keeps_active() {
    let w = controller(&["fixture"], &["second"]);
    let p = Peer::new(&w);
    p.capacity.set("2");
    switch(&w, "enabled", true, &["opencode"], 0);
    p.stand.set(vec![free_shell(&p, 1, true)]);
    p.stand.distinct_panes();
    let first = p.step(&w)["reserve"].clone();
    assert_eq!(first["act"], "started");
    let name = first["name"].as_str().unwrap();
    let response = answer(
        &w,
        "fixture",
        json!({"op":"register","name":name,"agent":"codex","provider_session":"s1"}),
    );
    assert_eq!(response["act"], "registered");
    take(&w, name, first["task"].as_str().unwrap());
    p.stand
        .set(vec![current(&p, 1, false), free_shell(&p, 2, true)]);
    w.apply("stop-main","commander",json!({"operation":"revoke_commission","commission":"commission","reason":"Suspend the main for a recovery drill"}));
    assert!(refused(&w, "fixture", with_held(&[name.to_string()], 1)).contains("No current main"));
    let tick = p.tick(&w);
    assert_eq!(tick.status.code(), Some(2));
    let windows = p.stand.posts(201).len();

    assert_eq!(windows, 1);
    assert_eq!(slots(&p).len(), 1);
    assert_eq!(ledger(&w)[0].2, "registered");
}

#[test]
fn real_duplicate_provider_two_windows() {
    let w = controller(&["fixture"], &["second"]);
    let p = Peer::new(&w);
    p.capacity.set("2");
    switch(&w, "enabled", true, &["opencode"], 0);
    p.stand.distinct_panes();
    p.stand.set(vec![free_shell(&p, 1, true)]);
    let first = p.step(&w)["reserve"].clone();
    assert_eq!(first["act"], "started");
    p.stand
        .set(vec![current(&p, 1, false), free_shell(&p, 2, true)]);
    let second = p.step(&w)["reserve"].clone();
    assert_eq!(second["act"], "started");
    let mut pane2 = current(&p, 2, false);
    pane2["session_id"] = json!("s1");
    p.stand.set(vec![current(&p, 1, false), pane2]);
    let tick = completed(&p, &w);
    assert_eq!(tick["act"], "look");
    let n = ledger(&w).iter().filter(|r| r.2 == "registered").count();
    let mut takes = 0;
    for r in [&first, &second] {
        let name = r["name"].as_str().unwrap();
        if thread(&w.show(), r["task"].as_str().unwrap())["session"] == name {
            take(&w, name, r["task"].as_str().unwrap());
            takes += 1;
        }
    }

    assert_eq!(takes, 1);
    assert_eq!(slots(&p).len(), 2);
    assert_eq!(
        n, 1,
        "the second provider observation must not grant access to another task"
    );
}

#[test]
fn competing_local_claim_after_reserve() {
    let w = controller(&["fixture"], &[]);
    let p = Peer::new(&w);
    p.capacity.set("1");
    p.stand.set(vec![p.shell()]);
    switch(&w, "enabled", true, &["opencode"], 0);
    fs::write(p.root.join("race-claim"), "").unwrap();
    let tick = completed(&p, &w);
    assert_eq!(tick["act"], "look");
    let n = p.stand.posts(201).len();
    let held = slots(&p);
    assert_eq!(held.len(), 1);
    assert_eq!(held[0]["owner"], "other-claim");
    assert_eq!(n, 0);
    assert_eq!(ledger(&w).len(), 1);
    assert_eq!(ledger(&w)[0].2, "finished");
}

#[test]
fn registered_write_failure_held_slot_retries_other_advances() {
    let w = controller(&["fixture"], &["second"]);
    let p = Peer::new(&w);
    p.capacity.set("2");
    switch(&w, "enabled", true, &["opencode"], 0);
    p.stand.distinct_panes();
    p.stand.set(vec![free_shell(&p, 1, true)]);
    let first = p.step(&w)["reserve"].clone();
    assert_eq!(first["act"], "started");
    let db = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).unwrap();
    db.execute_batch("CREATE TRIGGER trial_abort BEFORE UPDATE ON peer_starts WHEN NEW.state='registered' BEGIN SELECT RAISE(FAIL,'fixture interrupted ledger write'); END;").unwrap();
    p.stand
        .set(vec![current(&p, 1, false), free_shell(&p, 2, true)]);
    let tick = completed(&p, &w);
    let second = tick["reserve"].clone();
    let name = first["name"].as_str().unwrap();
    assert_eq!(entry(&tick, name)["act"], "look");
    assert_eq!(second["act"], "started");
    assert_ne!(first["task"], second["task"]);
    assert_eq!(ledger(&w).iter().filter(|r| r.2 == "reserved").count(), 2);
    db.execute_batch("DROP TRIGGER trial_abort;").unwrap();
    p.stand
        .set(vec![current(&p, 1, false), current(&p, 2, false)]);
    let next = p.step(&w);
    for r in [&first, &second] {
        let n = r["name"].as_str().unwrap();
        let t = r["task"].as_str().unwrap();
        assert_eq!(entry(&next, n)["act"], "register");
        take(&w, n, t);
    }
    assert_eq!(p.stand.posts(201).len(), 2);
    assert_eq!(slots(&p).len(), 2);
}

#[test]
fn shrink_count_with_two_local_holders_outside_prefix() {
    let w = controller(&["fixture"], &["second"]);
    let p = Peer::new(&w);
    p.capacity.set("4");
    switch(&w, "enabled", true, &["opencode"], 0);
    let device = || {
        let mut c = Command::new(env!("CARGO_BIN_EXE_ac"));
        c.arg("slot")
            .env("AC_SLOTS", p.root.join("slots"))
            .env("AC_SLOT_COUNT", p.capacity.get());
        c
    };
    let claims = (1..=4)
        .map(|n| {
            success(
                device()
                    .arg("claim")
                    .arg(p.root.join("project"))
                    .arg(format!("local-{n}"))
                    .output()
                    .unwrap(),
            )
        })
        .collect::<Vec<_>>();
    for x in &claims[..2] {
        success(
            device()
                .arg("release")
                .arg(x["token"].as_str().unwrap())
                .output()
                .unwrap(),
        );
    }
    p.capacity.set("2");
    assert_eq!(slots(&p).len(), 2);
    p.stand.distinct_panes();
    p.stand.set(vec![free_shell(&p, 1, true)]);
    let tick = completed(&p, &w);
    assert_eq!(tick["reserve"]["act"], "idle");
    let owned = slots(&p).len();
    let n = p.stand.posts(201).len();

    assert_eq!(n, 0);
    assert_eq!(
        owned, 2,
        "reducing configured slot count should not ignore existing local holders"
    );
    let attempted = device()
        .arg("claim")
        .arg(p.root.join("project"))
        .arg("local-next")
        .output()
        .unwrap();
    let ordinary = success(attempted);
    assert_eq!(ordinary["slot"], 1);
    success(
        device()
            .arg("release")
            .arg(ordinary["token"].as_str().unwrap())
            .output()
            .unwrap(),
    );
    success(
        device()
            .arg("release")
            .arg(claims[2]["token"].as_str().unwrap())
            .output()
            .unwrap(),
    );
    fs::write(p.root.join("race-claim"), "").unwrap();
    let raced = completed(&p, &w);
    assert_eq!(raced["reserve"]["act"], "look");
    assert_eq!(p.stand.posts(201).len(), 0);
    let holders = slots(&p);
    assert_eq!(holders.len(), 2);
    let competitor = holders
        .iter()
        .find(|row| row["owner"] == "other-claim")
        .unwrap();
    success(
        device()
            .arg("release")
            .arg(competitor["token"].as_str().unwrap())
            .output()
            .unwrap(),
    );
    let restarted = p.step(&w);
    assert_eq!(restarted["reserve"]["act"], "started");
    assert_eq!(slots(&p).len(), 2);
}
