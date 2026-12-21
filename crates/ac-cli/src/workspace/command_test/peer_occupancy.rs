use super::*;
use std::collections::BTreeSet;

fn slots(peer: &Peer) -> Vec<Value> {
    let o = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["slot", "list"])
        .env("AC_SLOTS", peer.root.join("slots"))
        .env("AC_SLOT_COUNT", peer.capacity.get())
        .output()
        .unwrap();
    let list = success(o);
    list["slots"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| !s["owner"].is_null())
        .cloned()
        .collect()
}
fn registered_slot(p: &Peer, name: &str) -> PathBuf {
    let row = slots(p).into_iter().find(|s| s["owner"] == name).unwrap();
    PathBuf::from(row["tree"].as_str().unwrap())
}
fn read_record(tree: &Path) -> Value {
    serde_json::from_slice(&fs::read(tree.join(".worker/.ac/worker.json")).unwrap()).unwrap()
}
fn free_shell(peer: &Peer, n: usize, codex: bool) -> Value {
    let base = peer.root.join(format!("slots/{n}"));
    let cwd = if codex { base } else { base.join("tree") };
    pane(
        &format!("%{}", n + 10),
        "shell",
        "",
        "running",
        json!({"pid":n+70,"started":n+70,"cwd":cwd}),
    )
}
fn current(peer: &Peer, n: usize, idle: bool) -> Value {
    let tree = peer.root.join(format!("slots/{n}/tree"));
    let r = read_record(&tree);
    let pid = n + 100;
    fs::write(tree.join(".worker/.ac/agent"), pid.to_string()).unwrap();
    pane(
        r["pane"].as_str().unwrap(),
        r["agent"].as_str().unwrap(),
        &format!("s{n}"),
        if idle { "idle" } else { "running" },
        json!({"pid":pid,"started":pid,"cwd":r["cwd"],"task":{"finished_at":idle.then_some(4)}}),
    )
}
fn take(w: &Workspace, name: &str, task: &str) {
    w.apply(
        &format!("take-{task}"),
        name,
        json!({"operation":"take","task":task,"expected":w.basis_for(task)}),
    );
}
fn with_held(names: &[String], free: usize) -> Value {
    let mut q = discover("fixture");
    q["held"] = json!(names);
    q["free_slots"] = json!(free);
    q
}
fn completed(peer: &Peer, w: &Workspace) -> Value {
    let out = peer.tick(w);
    assert!(
        matches!(out.status.code(), Some(0 | 2)),
        "unexpected tick exit {:?}",
        out.status
    );
    serde_json::from_slice(&out.stdout).unwrap()
}
fn launched(w: &Workspace, p: &Peer, n: usize) -> Vec<(String, String)> {
    p.stand.distinct_panes();
    let mut owners = Vec::new();
    for next in 1..=n {
        let mut view = (1..next).map(|i| current(p, i, false)).collect::<Vec<_>>();
        view.push(free_shell(p, next, true));
        p.stand.set(view);
        let response = p.step(w);
        let r = &response["reserve"];
        assert_eq!(
            r["act"], "started",
            "{} at #{} {:?}",
            r["reason"], next, r["act"]
        );
        let name = r["name"].as_str().unwrap().to_owned();
        let task = r["task"].as_str().unwrap().to_owned();
        assert_eq!(r["pane"], format!("%{}", 10 + next));
        owners.push((name, task));
    }
    p.stand.set((1..=n).map(|i| current(p, i, false)).collect());
    let full = p.step(w);
    assert_eq!(full["reserve"]["free_slots"], 0);
    for (name, task) in &owners {
        assert_eq!(thread(&w.show(), task)["session"], name.as_str());
        take(w, name, task);
    }
    owners
}

#[test]
fn simultaneous_ticks_use_two_distinct_panes() {
    let w = controller(&["fixture"], &["second", "third"]);
    let p = Peer::new(&w);
    p.capacity.set("2");
    p.stand.distinct_panes();
    switch(&w, "enabled", true, &[], 0);
    p.stand
        .set(vec![free_shell(&p, 1, true), free_shell(&p, 2, false)]);
    let a = p.spawn(&w);
    let b = p.spawn(&w);
    let c = p.spawn(&w);
    let result = [a, b, c].map(|c| success(c.wait_with_output().unwrap()));
    let mut starts = result
        .iter()
        .filter(|v| v["reserve"]["act"] == "started")
        .map(|v| &v["reserve"])
        .collect::<Vec<_>>();
    starts.sort_by_key(|v| v["pane"].as_str().unwrap());
    assert_eq!(starts.len(), 2);
    assert_eq!(starts[0]["pane"], "%11");
    assert_eq!(starts[1]["pane"], "%12");
    assert_ne!(starts[0]["task"], starts[1]["task"]);
    assert_eq!(p.stand.posts(201).len(), 2);
    p.stand
        .set(vec![current(&p, 1, false), current(&p, 2, false)]);
    let report = p.step(&w);
    for r in &starts {
        let name = r["name"].as_str().unwrap();
        assert_eq!(entry(&report, name)["act"], "register");
        take(&w, name, r["task"].as_str().unwrap());
    }
    assert_eq!(slots(&p).len(), 2);
}
#[test]
fn four_active_peers_return_two_and_refill_only_when_admitted() {
    let w = controller(&["fixture"], &["second", "third", "fourth", "fifth"]);
    w.apply("more-work","commander",json!({"operation":"wip","limit":6,"reason":"Allow six independent tasks while the first two stay active"}));
    w.apply("sixth","commander",json!({"operation":"open","title":"Another queued job","body":"Take this next.","requirements":"Report.","consumer":"commander","session":null}));
    let p = Peer::new(&w);
    p.capacity.set("4");
    switch(&w, "enabled", true, &["opencode"], 0);
    let owners = launched(&w, &p, 4);
    let accounts = (1..=4)
        .map(|n| {
            read_record(&p.root.join(format!("slots/{n}/tree")))["account_binding"].to_string()
        })
        .collect::<BTreeSet<_>>();
    let active = slots(&p).len();
    assert_eq!(active, 4);
    assert_eq!(accounts.len(), 1);
    assert!(!accounts.contains("null"));
    assert_eq!(
        owners.iter().map(|(_, t)| t).collect::<BTreeSet<_>>().len(),
        4
    );
    assert_eq!(p.stand.posts(201).len(), 4);

    for (name, task) in &owners[1..=2] {
        retire::report(&w, name, task);
    }
    p.stand
        .set((1..=4).map(|i| current(&p, i, i == 2 || i == 3)).collect());
    let exit = p.step(&w);
    for (name, _) in &owners[1..=2] {
        assert_eq!(entry(&exit, name)["act"], "exit");
    }
    for n in [2, 3] {
        fs::write(
            p.root.join(format!("slots/{n}/tree/.worker/.ac/status")),
            "0",
        )
        .unwrap();
    }
    p.stand
        .set(vec![current(&p, 1, false), current(&p, 4, false)]);
    fs::write(p.root.join("loadavg"), "99999.00 0 0 1/100 1\n").unwrap();
    let release = p.step(&w);
    for (name, _) in &owners[1..=2] {
        assert_eq!(entry(&release, name)["act"], "release");
    }
    assert_eq!(release["reserve"]["reason"], "overloaded");
    assert_eq!(slots(&p).len(), 2);
    fs::write(p.root.join("loadavg"), "0.01 0 0 1/100 1\n").unwrap();
    let mut replacement = Vec::new();
    for n in [2, 3] {
        let mut listed = vec![
            current(&p, 1, false),
            current(&p, 4, false),
            free_shell(&p, n, true),
        ];
        if n == 3 {
            listed.push(current(&p, 2, false));
        }
        p.stand.set(listed);
        let r = p.step(&w)["reserve"].clone();
        assert_eq!(r["act"], "started", "{}", r["reason"]);
        replacement.push((
            r["name"].as_str().unwrap().to_string(),
            r["task"].as_str().unwrap().to_string(),
        ));
    }
    p.stand
        .set((1..=4).map(|n| current(&p, n, false)).collect());
    assert_eq!(p.step(&w)["reserve"]["free_slots"], 0);
    for (name, task) in &replacement {
        take(&w, name, task);
    }
    assert_eq!(p.stand.posts(201).len(), 6);
    assert_eq!(slots(&p).len(), 4);
    assert_eq!(
        ledger(&w)
            .iter()
            .filter(|(_, _, s)| s == "registered")
            .count(),
        4
    );
    assert_eq!(
        ledger(&w)
            .iter()
            .filter(|(_, _, s)| s == "finished")
            .count(),
        2
    );
}

#[test]
fn impossible_capacity_has_no_reservation() {
    let w = controller(&["fixture"], &["second", "third", "fourth", "fifth"]);
    switch(&w, "enabled", true, &[], 0);
    let mut held = vec![];
    for _ in 0..5 {
        let q = with_held(&held, 9999);
        let listed = answer(&w, "fixture", q.clone());
        if listed["act"] != "offers" {
            break;
        }
        let reserved = answer(&w, "fixture", nominate(q, &listed["offers"][0]));
        if reserved["act"] != "reserved" {
            break;
        }
        held.push(reserved["name"].as_str().unwrap().to_string());
    }
    let open = ledger(&w)
        .iter()
        .filter(|(_, _, s)| s != "finished")
        .count();

    assert_eq!(open, 0, "an impossible snapshot must be refused");
}
#[test]
fn dropped_reserve_then_seat_off() {
    let w = controller(&["fixture"], &[]);
    switch(&w, "enabled", true, &["opencode"], 0);
    let p = Peer::new(&w);
    p.capacity.set("1");
    p.stand.set(vec![p.shell()]);
    let q = with_held(&[], 1);
    let list = answer(&w, "fixture", q.clone());
    let r = answer(&w, "fixture", nominate(q, &list["offers"][0]));
    assert_eq!(r["act"], "reserved");
    switch(&w, "off", false, &[], 1);
    let tick = completed(&p, &w);
    assert_eq!(tick["reserve"]["act"], "idle");
    let windows = p.stand.posts(201).len();

    assert_eq!(
        windows, 0,
        "replay opened a new pane after the commander switch went off"
    );
}

#[path = "peer_registration.rs"]
mod registration;

#[test]
fn lost_reserve_replays_before_an_unmapped_offer() {
    let w = controller(&["fixture"], &[]);
    switch(&w, "enabled", true, &["opencode"], 0);
    let p = Peer::new(&w);
    p.capacity.set("2");
    p.stand.set(vec![p.shell()]);
    let q = with_held(&[], 2);
    let list = answer(&w, "fixture", q.clone());
    let lost = answer(&w, "fixture", nominate(q, &list["offers"][0]));
    assert_eq!(lost["act"], "reserved");
    w.apply("repo","commander",json!({"operation":"repository","slug":"other-repo","reason":"No checkout here"}));
    w.apply("third","commander",json!({"operation":"open","title":"Missing checkout","body":"Other work","requirements":"Done","consumer":"commander","repository":"other-repo"}));
    let tick = completed(&p, &w);
    assert_eq!(tick["reserve"]["act"], "started", "{tick}");
    assert_eq!(tick["reserve"]["name"], lost["name"]);
    completed(&p, &w);
    assert_eq!(p.stand.posts(201).len(), 1);
    assert_eq!(ledger(&w).len(), 1);
}
