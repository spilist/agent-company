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
fn a_peer_nominates_past_unmapped_and_held_work_and_shows_the_shared_holdings() {
    let w = controller(&["fixture","other"], &["second"]);
    let peer = Peer::new(&w);
    switch(&w, "on", true, &[], 0);
    let map = peer.root.join("repositories.json");
    let saved = fs::read(&map).unwrap();
    fs::write(&map,"{}").unwrap();
    assert_eq!(peer.step(&w)["reserve"]["reason"],"unmapped");
    fs::write(&map,saved).unwrap();
    let list = || answer(&w, "fixture", discover("fixture"));
    let before = list();
    w.apply("progress",MAIN,json!({"operation":"comment","thread":TASK,"body":"Private progress."}));
    assert_eq!(list(), before, "conversation content must stay out of discovery");
    hold_slot(&peer, &peer.root.join("slots"));
    let reserved = answer(&w,"other",nominate(discover("other"),&before["offers"][1]));
    assert_eq!(reserved["task"],SECOND);
    w.apply("repo","commander",json!({"operation":"repository","slug":"other-repo","reason":"No checkout here"}));
    w.apply("third","commander",json!({"operation":"open","title":"Missing checkout","body":"Other work","requirements":"Done","consumer":"commander","repository":"other-repo"}));
    for unmapped in [1, 0] {
        if unmapped == 0 {
            w.apply("asked","commander",json!({"operation":"comment","thread":THIRD,"body":"Do this one first."}));
        }
        let list = list();
        assert_eq!(list["offers"][unmapped]["repository"],"other-repo");
        assert_eq!(list["offers"][1-unmapped]["task"],TASK);
        let output = peer.tick(&w);
        assert!(!output.status.success());
        let tick: Value = serde_json::from_slice(&output.stdout).unwrap();
        let wait = &tick["reserve"];
        assert_eq!((&wait["reason"], &wait["task"]), (&json!("held"), &json!(TASK)), "{tick}");
        assert_eq!(wait["held"], list["held"]);
        assert_eq!(wait["held"][0]["task"], SECOND);
        assert_eq!(ledger(&w).len(),1);
    }
    assert_eq!(answer(&w,"other",json!({"op":"finish","name":reserved["name"],"gone":true}))["act"], "finished");
    peer.stand.set(vec![pane("%5","shell","","running",json!({"pid":77,"started":5,"cwd":peer.root.join("slots/2")}))]);
    let tick = peer.step(&w);
    assert_eq!(tick["reserve"]["task"],SECOND,"{tick}");
    assert_eq!(ledger(&w).len(), 2);
    assert_eq!(answer(&w, "other", nominate(discover("other"), &before["offers"][0]))["task"], TASK);
}

#[test]
fn each_survey_and_the_switch_decide_what_a_host_is_offered_and_reserves() {
    let w = controller(&["peer-b", "peer-c"], &[]);
    let kept = || -> Value {
        let db = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).unwrap();
        let text: String = db
            .query_row("SELECT value FROM seat_state WHERE key='peer_request_peer-b'", [], |r| r.get(0))
            .unwrap();
        serde_json::from_str(&text).unwrap()
    };
    let ask = |request: Value| answer(&w, "peer-c", request);
    answer(&w, "peer-b", discover("peer-b"));
    assert_eq!((kept()["ok"].clone(), kept()["problem"].clone()), (json!(true), Value::Null));
    assert_eq!((kept()["act"].clone(), kept()["reason"].clone()), (json!("idle"), json!("disabled")));
    refused(&w, "peer-b", discover("peer-c"));
    assert_eq!(kept()["ok"], false);
    assert!(kept()["problem"].is_string() && kept()["at"].is_u64(), "{}", kept());

    switch(&w, "on", true, &["codex@peer-b"], 0);
    let mut hot = discover("peer-c");
    let at = hot["survey"]["checked_at"].as_u64().unwrap();
    hot["survey"]["machine"] = json!({"observed_at":at,"mobility":"fixed","intent":"absent","load_per_mille":3486,"cpus":36});
    assert_eq!(ask(hot.clone())["reason"], "overloaded");
    let mut stale = hot.clone();
    stale["survey"]["machine"]["observed_at"] = json!(at.saturating_sub(120_000));
    assert_eq!(ask(stale)["act"], "offers");
    hot["survey"]["machine"]["load_per_mille"] = json!(555);
    let offer = ask(hot)["offers"][0].clone();
    let mut spent = nominate(discover("peer-c"), &offer);
    spent["survey"]["agents"]["codex"]["quota"]["positive"] = json!(false);
    for unfit in [ask(spent), answer(&w, "peer-b", nominate(discover("peer-b"), &offer))] {
        assert_eq!(
            (&unfit["act"], &unfit["reason"], &unfit["fit"]),
            (&json!("idle"), &json!("ineligible"), &json!(false)),
            "{unfit}"
        );
    }
    assert!(ledger(&w).is_empty());

    // An older peer: Codex fits, and OpenCode reports a positive Go balance but no free route.
    let mut old = discover("peer-c");
    old["survey"]["agents"]["opencode"] = old["survey"]["agents"]["codex"].clone();
    let reply = ask(nominate(old.clone(), &offer));
    assert_eq!(reply["act"], "reserved", "{reply}");
    let skips = |reply: &Value, agent: &str| reply["skip"].as_array().unwrap().contains(&json!(agent));
    assert!(!skips(&reply, "codex"), "{reply}");
    assert!(skips(&reply, "opencode"), "the peer's own rotation must not reach its Kimi default: {reply}");
    let again = ask(old.clone());
    assert_eq!((&again["name"], skips(&again, "opencode")), (&reply["name"], true));
    // A replay follows the survey sent with it: once OpenCode reports its free route, it is no
    // longer skipped. A free route claimed for codex is ignored here; the fit test covers quota.
    let agents = &mut old["survey"]["agents"];
    agents["codex"]["free"] = json!(true);
    agents["codex"]["quota"]["positive"] = json!(false);
    agents["opencode"]["free"] = json!(true);
    let current = ask(old);
    assert_eq!(current["name"], reply["name"]);
    assert!(!skips(&current, "opencode"), "a peer reporting the free route may choose OpenCode: {current}");

    assert_eq!(ask(json!({"op":"finish","name":reply["name"],"gone":true}))["act"], "finished");
    w.apply("cancel","commander",json!({"operation":"cancel","task":TASK,"expected":w.basis_for(TASK),"reason":"Done"}));
    let empty = ask(discover("peer-c"));
    assert_eq!((&empty["act"], &empty["reason"]), (&json!("idle"), &json!("empty")), "closed work: {empty}");
}
