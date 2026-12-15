//! The two requests of a peer tick, including competing snapshots.
use super::*;

pub(super) fn discover(host: &str) -> Value {
    let at = time();
    json!({"op":"discover","free_slots":1,"survey":{"host":host,"checked_at":at,
        "agents":{"codex":{"profile":"recognized","observer":true,"configured":true,
        "quota":{"updated_at":at,"positive":true,"reset_at":null}}}}})
}

pub(super) fn nominate(mut query: Value, row: &Value) -> Value {
    query["op"] = json!("reserve");
    query["choice"] = row.clone();
    query["repositories"] = json!(["ac"]);
    query
}

pub(super) fn ledger(w: &Workspace) -> Vec<(String, String, String)> {
    let db = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).unwrap();
    let mut statement = db
        .prepare("SELECT name,host,state FROM peer_starts ORDER BY reserved_at,name")
        .unwrap();
    statement
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

pub(super) fn thread(view: &Value, task: &str) -> Value {
    view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task)
        .unwrap()
        .clone()
}

/// Record only discovery and nomination in the transfer test's temporary directory.
pub(super) fn command(w: &Workspace, root: &Path) -> Vec<String> {
    let mut args = host_command(w, "fixture");
    let capture = root.join("wire");
    if capture.is_dir() {
        args.splice(0..0, [
            "/bin/sh".into(), "-ec".into(),
            r#"body=$(cat)
printf '%s\n' "$body" >> "$0/requests"
reply=$(printf '%s' "$body" | "$@")
printf '%s\n' "$reply" >> "$0/replies"
printf '%s' "$reply""#.into(),
            capture.display().to_string(),
        ]);
    }
    args
}

fn hold_slot(peer: &Peer, slots: &Path) {
    let claim = success(Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["slot", "claim"]).arg(peer.root.join("project")).arg("local-worker")
        .env("AC_SLOTS", slots).env("AC_SLOT_COUNT","5").output().unwrap());
    let record = Path::new(claim["tree"].as_str().unwrap()).join(".worker");
    fs::create_dir_all(&record).unwrap();
    fs::write(record.join("worker.json"), json!({"task":TASK}).to_string()).unwrap();
}

#[test]
fn stale_claims_never_substitute_a_task_even_on_the_same_host() {
    let w = controller(&["fixture","other"], &["second"]);
    switch(&w, "on", true, &[], 0);
    let list = || answer(&w, "fixture", discover("fixture"));
    let claim = |row| answer(&w,"fixture",nominate(discover("fixture"),row));
    let first = list();
    switch(&w, "skip", true, &["opencode"], 1);
    assert_eq!(claim(&first["offers"][0])["reason"], "stale");
    let current = list();
    let a = &current["offers"][0];
    let b = &current["offers"][1];
    let mut stale = nominate(discover("fixture"),a);
    stale["survey"]["checked_at"] = json!(1);
    assert_eq!(answer(&w,"fixture",stale)["current"],false);
    let reserved = claim(b);
    assert_eq!(reserved["task"], SECOND);
    assert_eq!(claim(a)["reason"], "stale");
    assert_eq!(list()["task"], SECOND);
    let peer = Peer::new(&w);
    hold_slot(&peer, &w.directory.path().join("slots"));
    assert_eq!(answer(&w,"other",nominate(discover("other"),a))["reason"], "stale");
    let held = answer(&w,"other",discover("other"));
    assert_eq!(held["reason"],"held");
    let holdings = |phase: &str| json!([
        {"task":TASK,"owner":"local-worker","phase":phase,"host":"local"},
        {"task":SECOND,"owner":reserved["name"],"phase":"reserved","host":"fixture"}
    ]);
    assert_eq!(held["held"], holdings("held"));
    let db = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).unwrap();
    db.execute("INSERT INTO seat_starts(name,task,started_at,state) VALUES('local-worker',?1,1,'confirmed')",[TASK]).unwrap();
    assert_eq!(answer(&w,"other",discover("other"))["held"], holdings("started"));
    assert_eq!(ledger(&w).len(),1);
}

#[test]
fn a_peer_skips_its_held_task_and_nominates_only_one_from_the_shared_list() {
    let w = controller(&["fixture","other"], &["second"]);
    let peer = Peer::new(&w);
    let wire = peer.root.join("wire");
    fs::create_dir(&wire).unwrap();
    switch(&w, "on", true, &[], 0);
    let map = peer.root.join("repositories.json");
    let saved = fs::read(&map).unwrap();
    fs::write(&map,"{}").unwrap();
    assert_eq!(peer.step(&w)["reserve"]["reason"],"unmapped");
    w.apply("large","commander",json!({"operation":"comment","thread":TASK,"body":"private ".repeat(1000)}));
    assert_eq!(peer.step(&w)["reserve"]["reason"],"unmapped");
    fs::write(&map,saved).unwrap();
    hold_slot(&peer, &peer.root.join("slots"));
    peer.stand.set(vec![pane("%5","shell","","running",json!({"pid":77,"started":5,"cwd":peer.root.join("slots/2")}))]);
    let tick = peer.step(&w);
    assert_eq!(tick["reserve"]["task"],SECOND,"{tick}");
    let read = |file| {
        let bytes=fs::read(wire.join(file)).unwrap();
        eprintln!("wire {file} total {} bytes",bytes.len());
        serde_json::Deserializer::from_slice(&bytes).into_iter::<Value>()
            .collect::<Result<Vec<_>,_>>().unwrap()
    };
    let requests = read("requests");
    let replies = read("replies");
    assert_eq!(requests.len(),4);
    assert_eq!(replies.len(),4);
    assert_eq!(replies[0],replies[1]);
    assert_eq!(replies[1],replies[2]);
    for request in &requests[..3] {
        assert_eq!(request["op"],"discover");
        assert_eq!(request.as_object().unwrap().len(),3);
        assert!(request.to_string().len()<2048);
    }
    assert_eq!(requests[3]["choice"],replies[0]["offers"][1]);
    assert_eq!(requests[3]["op"],"reserve");
    assert!(replies[0].to_string().len()<600);
    assert!(!replies[0].to_string().contains("private"));
    assert_eq!(answer(&w,"other",nominate(discover("other"),&replies[0]["offers"][0]))["task"],TASK);
    eprintln!("peer wire bytes {:?} {:?}",requests.iter().map(|v|v.to_string().len()).collect::<Vec<_>>(),replies.iter().map(|v|v.to_string().len()).collect::<Vec<_>>());
}

#[test]
fn empty_discovery_excludes_closed_work() {
    let w = controller(&["fixture"], &[]);
    switch(&w,"on",true,&[],0);
    w.apply("cancel","commander",json!({"operation":"cancel","task":TASK,"expected":w.basis_for(TASK),"reason":"Done"}));
    let empty = answer(&w,"fixture",discover("fixture"));
    assert_eq!(empty,json!({"act":"idle","reason":"empty","held":[]}));
    eprintln!("empty response bytes {}",empty.to_string().len());
}

#[test]
fn a_retry_deadline_is_visible_on_either_side_of_a_manual_task() {
    let w = controller(&["fixture"], &["second"]);
    switch(&w, "on", true, &[], 0);
    let list = || answer(&w,"fixture",discover("fixture"));
    assert_eq!(list()["offers"].as_array().unwrap().len(),2);
    let db = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).unwrap();
    for (manual, retry) in [(TASK, SECOND), (SECOND, TASK)] {
        let policy = json!({"sessions":{},"tasks":{(manual):{"expected":w.basis_for(manual),"capabilities":[]}}});
        fs::write(w.store.join("worker-pull.json"),policy.to_string()).unwrap();
        db.execute("DELETE FROM retry_after",[]).unwrap();
        db.execute("INSERT INTO retry_after(task,report,trigger,deadline,failures) VALUES(?1,'','peer',unixepoch('now')+120,1)",[retry]).unwrap();
        assert_eq!(list()["reason"],"backoff");
    }
}

#[test]
fn local_holds_survive_unmapped_offers_in_either_order_and_keep_shared_evidence() {
    for key in ["before","third"] {
        let w = controller(&["fixture","other"], &["second"]);
        switch(&w,"on",true,&[],0);
        let peer = Peer::new(&w);
        hold_slot(&peer,&peer.root.join("slots"));
        let other = answer(&w,"other",discover("other"));
        let reserved = answer(&w,"other",nominate(discover("other"),&other["offers"][1]));
        assert_eq!(reserved["task"],SECOND);
        w.apply("repo","commander",json!({"operation":"repository","slug":"other-repo","reason":"No checkout here"}));
        w.apply(key,"commander",json!({"operation":"open","title":"Missing checkout","body":"Other work","requirements":"Done","consumer":"commander","repository":"other-repo"}));
        let list = answer(&w,"fixture",discover("fixture"));
        let index = usize::from(key=="third");
        assert_eq!(list["offers"][index]["repository"],"other-repo");
        assert_eq!(list["offers"][1-index]["task"],TASK);
        let output=peer.tick(&w);
        assert!(!output.status.success());
        let tick:Value=serde_json::from_slice(&output.stdout).unwrap();
        let wait=&tick["reserve"];
        assert_eq!(wait["reason"],"held","{tick}");
        assert_eq!(wait["task"],TASK);
        assert_eq!(wait["held"],list["held"]);
        assert_eq!(wait["held"][0]["task"],SECOND);
        assert_eq!(ledger(&w).len(),1);
    }
}
