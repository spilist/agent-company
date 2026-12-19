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
    switch(&w, "on", true, &[], 0);
    let map = peer.root.join("repositories.json");
    let saved = fs::read(&map).unwrap();
    fs::write(&map,"{}").unwrap();
    assert_eq!(peer.step(&w)["reserve"]["reason"],"unmapped");
    let list = || answer(&w, "fixture", discover("fixture"));
    let before = list();
    w.apply("progress","commander",json!({"operation":"comment","thread":TASK,"body":"Private progress."}));
    assert_eq!(list(), before, "conversation content must stay out of discovery");
    fs::write(&map,saved).unwrap();
    hold_slot(&peer, &peer.root.join("slots"));
    peer.stand.set(vec![pane("%5","shell","","running",json!({"pid":77,"started":5,"cwd":peer.root.join("slots/2")}))]);
    let tick = peer.step(&w);
    assert_eq!(tick["reserve"]["task"],SECOND,"{tick}");
    assert_eq!(ledger(&w).len(), 1);
    assert_eq!(answer(&w, "other", nominate(discover("other"), &before["offers"][0]))["task"], TASK);
}

#[test]
fn empty_discovery_excludes_closed_work() {
    let w = controller(&["fixture"], &[]);
    switch(&w,"on",true,&[],0);
    w.apply("cancel","commander",json!({"operation":"cancel","task":TASK,"expected":w.basis_for(TASK),"reason":"Done"}));
    let empty = answer(&w,"fixture",discover("fixture"));
    assert_eq!(empty["act"], "idle");
    assert_eq!(empty["reason"], "empty");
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
        assert_eq!(list["offers"][0]["task"],TASK);
        assert_eq!(list["offers"][1]["repository"],"other-repo");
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

/// How a host's latest request ended is kept for the reach reading, so a refused or stopped
/// peer loop is seen on the controller.
#[test]
fn the_controller_keeps_how_each_hosts_latest_request_ended() {
    let w = controller(&["peer-b"], &[]);
    let kept = || -> Value {
        let db = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).unwrap();
        let text: String = db
            .query_row("SELECT value FROM seat_state WHERE key='peer_request_peer-b'", [], |r| r.get(0))
            .unwrap();
        serde_json::from_str(&text).unwrap()
    };
    answer(&w, "peer-b", discover("peer-b"));
    assert_eq!((kept()["ok"].clone(), kept()["problem"].clone()), (json!(true), Value::Null));
    assert_eq!(kept()["act"], "idle");
    assert_eq!(kept()["reason"], "disabled");
    refused(&w, "peer-b", discover("peer-c"));
    assert_eq!(kept()["ok"], false);
    assert!(kept()["problem"].is_string() && kept()["at"].is_u64(), "{}", kept());
}

/// A CLI skipped on one host makes that host unfit for the task while another host reserves it.
#[test]
fn a_skip_naming_one_host_leaves_the_task_to_the_other() {
    let w = controller(&["peer-b", "peer-c"], &[]);
    switch(&w, "on", true, &["codex@peer-b"], 0);
    let list = answer(&w, "peer-c", discover("peer-c"));
    let claim = |host| nominate(discover(host), &list["offers"][0]);
    let skipped = answer(&w, "peer-b", claim("peer-b"));
    assert_eq!((&skipped["act"], &skipped["fit"]), (&json!("idle"), &json!(false)), "{skipped}");
    assert_eq!(answer(&w, "peer-c", claim("peer-c"))["act"], "reserved");
}

#[test]
fn peer_reservation_applies_same_day_free_exhaustion_to_the_survey() {
    let w = controller(&["fixture"], &[]);
    switch(&w, "on", true, &[], 0);
    let at = time();
    let survey = |positive: bool| {
        json!({"host":"fixture","checked_at":at,"agents":{"opencode":{
            "profile":"recognized","observer":true,"configured":true,
            "quota":{"updated_at":at,"positive":positive,"reset_at":null},
            "free":true,"free_exhausted":true
        }}})
    };
    let asked = json!({"op":"discover","free_slots":1,"survey":survey(true)});
    let offer = answer(&w, "fixture", asked)["offers"][0].clone();
    let choose = |positive: bool| {
        let mut query = nominate(json!({"op":"discover","free_slots":1,"survey":survey(positive)}), &offer);
        query["survey"]["checked_at"] = json!(at);
        query
    };
    let refused = answer(&w, "fixture", choose(false));
    assert_eq!(
        (&refused["act"], &refused["reason"], &refused["fit"]),
        (&json!("idle"), &json!("ineligible"), &json!(false)),
        "{refused}"
    );
    let reserved = answer(&w, "fixture", choose(true));
    assert_eq!(reserved["act"], "reserved", "{reserved}");
    assert!(!reserved["skip"].as_array().unwrap().contains(&json!("opencode")), "{reserved}");
}

#[test]
fn fresh_overload_defers_a_peer_and_stale_or_low_load_stays_available() {
    let w = controller(&["fixture"], &[]);
    switch(&w, "on", true, &[], 0);
    let mut hot = discover("fixture");
    let at = hot["survey"]["checked_at"].as_u64().unwrap();
    hot["survey"]["machine"] = json!({"observed_at":at,"mobility":"fixed","intent":"absent","load_per_mille":3486,"cpus":36});
    assert_eq!(answer(&w, "fixture", hot.clone())["reason"], "overloaded");
    let mut stale = hot.clone();
    stale["survey"]["machine"]["observed_at"] = json!(at.saturating_sub(120_000));
    assert_eq!(answer(&w, "fixture", stale)["act"], "offers");
    let mut cool = discover("fixture");
    cool["survey"]["machine"] = json!({"observed_at":at,"mobility":"fixed","intent":"absent","load_per_mille":555,"cpus":36});
    assert_eq!(answer(&w, "fixture", cool)["act"], "offers");
    assert!(ledger(&w).is_empty());
}

#[test]
fn prose_about_linux_never_removes_macos_from_the_shared_offers() {
    let w = controller(&["fixture"], &["second"]);
    switch(&w, "on", true, &[], 0);
    let opened = w.apply(
        "linux-task",
        "commander",
        json!({"operation":"open","title":"격리를 리눅스에 묶지 않고, macOS 대원도 보고할 수 있다","body":"Check the portability task","requirements":"리눅스 의존을 없애 macOS 대원도 보고한다","consumer":"commander","session":null}),
    );
    let task = opened["result"]["object"].as_str().unwrap().to_owned();
    let with_os = |os: &str| {
        let mut query = discover("fixture");
        let at = query["survey"]["checked_at"].as_u64().unwrap();
        query["survey"]["machine"] = json!({"observed_at":at,"mobility":"fixed","intent":"absent","os":os});
        query
    };
    let mac = answer(&w, "fixture", with_os("macos"));
    let offers = mac["offers"].as_array().unwrap();
    let row = offers.iter().find(|row| row["task"] == task.as_str()).unwrap();
    assert_eq!(row["grounds"]["task"], task.as_str(), "{mac}");
    assert!(row["grounds"]["goal"]["remaining_count"].is_u64(), "{mac}");
    let linux = answer(&w, "fixture", with_os("linux"));
    assert!(linux["offers"].as_array().unwrap().iter().any(|row| row["task"] == task.as_str()), "{linux}");
    assert_eq!(mac["offers"], linux["offers"], "host os alone does not reorder or drop prose-only tasks");
}

#[test]
fn a_reservation_after_cancel_sees_the_locked_journal_not_the_offer() {
    let w = controller(&["fixture"], &["second"]);
    switch(&w, "on", true, &[], 0);
    let list = answer(&w, "fixture", discover("fixture"));
    let offer = list["offers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["task"] == TASK)
        .unwrap()
        .clone();
    w.apply(
        "cancel-offered",
        "commander",
        json!({"operation":"cancel","task":TASK,"expected":w.basis_for(TASK),"reason":"Taken elsewhere"}),
    );
    let refused = answer(&w, "fixture", nominate(discover("fixture"), &offer));
    assert_ne!(refused["act"], "reserved", "{refused}");
    assert!(ledger(&w).is_empty(), "{refused}");
}
