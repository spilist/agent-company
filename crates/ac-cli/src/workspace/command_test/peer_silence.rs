use super::*;
use super::super::super::delivery::until;

const MINUTE: u64 = 60_000;

fn seat_state(w: &Workspace) -> rusqlite::Connection {
    let db = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).unwrap();
    db.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
    db
}

fn set(w: &Workspace, key: &str, at: u64) {
    seat_state(w).execute("INSERT INTO seat_state(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", rusqlite::params![key, at.to_string()]).unwrap();
}

fn get_ms(w: &Workspace, key: &str) -> Option<u64> {
    use rusqlite::OptionalExtension;
    let value: Option<String> = seat_state(w).query_row("SELECT value FROM seat_state WHERE key=?1", [key], |r| r.get(0)).optional().unwrap();
    value.and_then(|v| v.parse().ok())
}

fn one_pass(w: &Workspace) {
    let after = time();
    let started = until("a silence pass", || get_ms(w, "silence_alive_at").filter(|at| *at > after));
    until("the next silence pass", || get_ms(w, "silence_alive_at").filter(|at| *at > started));
}

fn silent_controller_with(peers: &[&str], more: &[&str], silence_seconds: Option<&str>) -> Workspace {
    let mut w = controller(peers, more);
    w.stop();
    let project = w.directory.path().join("controller-project");
    fs::create_dir_all(&project).unwrap();
    git(&project, &["init", "--quiet"]);
    git(&project, &["commit", "--quiet", "--allow-empty", "--message", "First"]);
    fs::write(w.directory.path().join("repositories.json"), json!({"ac": project}).to_string()).unwrap();
    fs::write(w.directory.path().join("silence-fast"), silence_seconds.unwrap_or("")).unwrap();
    w.start();
    roster(&w, peers);
    w
}

fn push_checkpoint(root: &std::path::Path, handoff: &str) -> String {
    let (origin, project) = (root.join("origin.git"), root.join("controller-project"));
    fs::create_dir_all(&origin).unwrap();
    git(&origin, &["init", "--quiet", "--bare"]);
    git(&project, &["remote", "add", "origin", origin.to_str().unwrap()]);
    fs::write(project.join("work-in-progress.txt"), "only on the silent machine\n").unwrap();
    git(&project, &["add", "work-in-progress.txt"]);
    git(&project, &["commit", "--quiet", "--message", "Checkpoint"]);
    git(&project, &["push", "--quiet", "origin", &format!("HEAD:refs/heads/{handoff}")]);
    String::from_utf8(Command::new("git").arg("-C").arg(&project).args(["rev-parse", "HEAD"]).output().unwrap().stdout).unwrap()
}

fn silent_controller(peers: &[&str], more: &[&str]) -> Workspace {
    silent_controller_with(peers, more, None)
}

fn slots_free(peer: &Peer) -> bool {
    let list = Command::new(env!("CARGO_BIN_EXE_ac")).args(["slot", "list"]).env("AC_SLOTS", peer.root.join("slots")).env("AC_SLOT_COUNT", "5").output().unwrap();
    let list: Value = serde_json::from_slice(&list.stdout).unwrap();
    list["slots"].as_array().unwrap().iter().all(|slot| slot["owner"].is_null())
}

fn task(view: &Value, id: &str) -> Value {
    view["journal"]["tasks"].as_array().unwrap().iter().find(|t| t["id"] == id).unwrap().clone()
}

fn said(view: &Value, id: &str) -> Vec<String> {
    view["comments"].as_array().unwrap().iter().filter(|c| c["thread"] == id && c["actor"] == MAIN).map(|c| c["body"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn a_silent_peer_loses_its_task_fenced_and_another_host_continues_from_its_pushed_commit() {
    let w = silent_controller(&["fixture", "peer-c"], &[]);
    let peer = Peer::new(&w);
    let root = w.directory.path().to_path_buf();
    let origin = root.join("origin.git");
    switch(&w, "on", true, &[], 0);
    peer.stand.set(vec![peer.shell()]);
    let start = peer.step(&w);
    let name = start["reserve"]["name"].as_str().unwrap().to_owned();
    let files = peer.slot().join("tree/.worker/.ac");
    fs::write(files.join("agent"), "123").unwrap();
    let pane = |state: &str| super::pane("%5", "codex", "native-a", state, json!({"pid":123,"started":6,"cwd":peer.slot(),"task":{"finished_at":1}}));
    peer.stand.set(vec![pane("running")]);
    assert_eq!(peer.follow(&w)["act"], "register");
    let taken = w.apply("take", &name, json!({"operation":"take","task":TASK,"expected":w.basis_for(TASK)}));
    let sortie = task(&w.show(), TASK)["current_sortie"].clone();
    let handoff = taken["result"]["handoff"].as_str().unwrap().to_owned();
    assert_eq!(handoff, format!("worker/{name}@{TASK}"), "the ref take names");
    let checkpoint = push_checkpoint(&root, &handoff);
    let now = time();
    set(&w, "silence_since", now - 120 * MINUTE);
    set(&w, "heard_host_fixture", now - 60 * MINUTE);
    set(&w, &format!("heard_session_{name}"), now - 60 * MINUTE);
    until("the silent reservation to end", || ledger(&w).iter().any(|(n, _, s)| *n == name && s == "finished").then_some(()));
    let view = w.show();
    assert_eq!(task(&view, TASK)["state"]["phase"], "ready");
    assert_eq!(thread(&view, TASK)["session"], MAIN);
    let grant = view["grants"].as_array().unwrap().iter().find(|g| g["id"] == format!("{name}-grant")).unwrap().clone();
    assert!(!grant["revoked_at"].is_null(), "the silent worker is fenced");
    let words = said(&view, TASK);
    assert_eq!(words.len(), 1, "{words:?}");
    assert!(words[0].contains(&format!("{handoff} at {}", checkpoint.trim())), "{words:?}");
    w.reject("late-report", &name, json!({"operation":"report","task":TASK,"expected":w.basis_for(TASK),"sortie":sortie,"summary":"Late.","evidence":[{"reference":"fixture","observation":"late"}]}));
    w.reject("late-take", &name, json!({"operation":"take","task":TASK,"expected":w.basis_for(TASK)}));
    let offers = answer(&w, "peer-c", discover("peer-c"));
    let row = offers["offers"].as_array().unwrap().iter().find(|o| o["task"] == TASK).cloned().unwrap_or_else(|| panic!("{offers}"));
    let reserved = answer(&w, "peer-c", nominate(discover("peer-c"), &row));
    assert_eq!(reserved["act"], "reserved", "{reserved}");
    let successor = reserved["name"].as_str().unwrap().to_owned();
    let registered = answer(&w, "peer-c", json!({"op":"register","name":successor,"agent":"codex","provider_session":"native-c"}));
    assert_eq!(registered["act"], "registered", "{registered}");
    w.apply("successor-take", &successor, json!({"operation":"take","task":TASK,"expected":w.basis_for(TASK)}));
    let fresh = root.join("successor-checkout");
    assert!(Command::new("git").args(["clone", "--quiet"]).arg(&origin).arg(&fresh).status().unwrap().success());
    git(&fresh, &["fetch", "--quiet", "origin", &handoff]);
    git(&fresh, &["checkout", "--quiet", "FETCH_HEAD"]);
    let fetched = String::from_utf8(Command::new("git").arg("-C").arg(&fresh).args(["rev-parse", "HEAD"]).output().unwrap().stdout).unwrap();
    assert_eq!(fetched, checkpoint, "the commit the comment names is the one a successor fetches");
    assert_eq!(fs::read_to_string(fresh.join("work-in-progress.txt")).unwrap(), "only on the silent machine\n");
    peer.stand.set(vec![pane("idle")]);
    let dirty_file = peer.slot().join("tree/uncommitted.txt");
    fs::write(&dirty_file, "keep this work").unwrap();
    let held = peer.follow(&w);
    assert_ne!(held["act"], "close", "{held}");
    assert!(dirty_file.exists());
    fs::remove_file(dirty_file).unwrap();
    peer.stand.set(vec![super::pane("%5", "codex", "other-session", "idle", json!({"pid":123,"started":6,"cwd":peer.slot(),"task":{"finished_at":1}}))]);
    let foreign = peer.follow(&w);
    assert_eq!(foreign["act"], "wait", "{foreign}");
    peer.stand.set(vec![pane("idle")]);
    let closed = peer.follow(&w);
    assert_eq!(closed["act"], "close", "{closed}");
    assert!(w.credential(&name).exists());
    assert_eq!(answer(&w, "fixture", json!({"op":"finish","name":name,"gone":true}))["act"], "finished", "a finish whose reply the peer lost");
    assert!(!w.credential(&name).exists());
    peer.stand.set(vec![]);
    let released = peer.follow(&w);
    assert_eq!(released["act"], "release", "{released}");
    assert!(slots_free(&peer), "the slot is free again");
    assert!(ledger(&w).iter().any(|(n, h, s)| *n == successor && h == "peer-c" && s == "registered"));
}

#[test]
fn a_machine_heard_within_the_threshold_or_before_observation_keeps_its_work() {
    let w = silent_controller(&["fixture"], &[]);
    let peer = Peer::new(&w);
    switch(&w, "on", true, &[], 0);
    peer.stand.set(vec![peer.shell()]);
    let name = peer.step(&w)["reserve"]["name"].as_str().unwrap().to_owned();
    fs::write(peer.slot().join("tree/.worker/.ac/agent"), "123").unwrap();
    peer.stand.set(vec![super::pane("%5", "codex", "native-a", "running", json!({"pid":123,"started":6,"cwd":peer.slot(),"task":{"finished_at":1}}))]);
    assert_eq!(peer.follow(&w)["act"], "register");
    w.apply("take", &name, json!({"operation":"take","task":TASK,"expected":w.basis_for(TASK)}));
    let unrelated = push_checkpoint(w.directory.path(), &format!("worker/{name}"));
    let (host, session) = ("heard_host_fixture".to_owned(), format!("heard_session_{name}"));
    let kept = |why: &str| {
        one_pass(&w);
        assert!(ledger(&w).iter().any(|(n, _, s)| *n == name && s == "registered"), "{why}");
        assert_eq!(task(&w.show(), TASK)["state"]["phase"], "running", "{why}");
    };
    let now = time();
    set(&w, "silence_since", now - 120 * MINUTE);
    set(&w, &host, now - 29 * MINUTE);
    set(&w, &session, now - 60 * MINUTE);
    kept("a host heard within the threshold");
    set(&w, &session, now - MINUTE);
    set(&w, &host, now - 60 * MINUTE);
    kept("a worker heard within the threshold");
    set(&w, "silence_since", time() - 10 * MINUTE);
    set(&w, &session, now - 60 * MINUTE);
    kept("silence before the controller observed");
    set(&w, "silence_since", now - 120 * MINUTE);
    set(&w, "silence_alive_at", time() - MINUTE);
    until("the silent reservation to end", || ledger(&w).iter().any(|(n, _, s)| *n == name && s == "finished").then_some(()));
    assert_eq!(get_ms(&w, "silence_since"), Some(now - 120 * MINUTE));
    let words = said(&w.show(), TASK);
    assert_eq!(words.len(), 1);
    assert!(words[0].contains(&format!("Checkpoint unverified: origin has no worker/{name}@{TASK}")), "{words:?}");
    assert!(!words[0].contains(unrelated.trim()) && !words[0].contains("Continue from"), "{words:?}");
    until("an outage to restart observation", || {
        set(&w, "silence_alive_at", time() - 10 * MINUTE);
        one_pass(&w);
        get_ms(&w, "silence_since").filter(|since| *since > now)
    });
}

#[test]
fn a_silent_standing_member_gives_back_running_work_task_by_task_and_keeps_its_waits() {
    let w = silent_controller(&[], &["second", "third", "fourth"]);
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("cron-far", "commander", json!({"operation":"register","session":"cron-far","engine":"claude","provider_session":"cron-far","label":"cron-far"}));
    w.apply("cron-far-grant", "commander", json!({"operation":"grant","session":"cron-far","scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Standing member"}));
    assert!(Command::new(env!("CARGO_BIN_EXE_ac")).args(["workspace", "key"]).arg(&w.store).arg("cron-far").output().unwrap().status.success());
    let handoff = w.apply("take-a", "cron-far", json!({"operation":"take","task":TASK,"expected":w.basis_for(TASK)}))["result"]["handoff"].as_str().unwrap().to_owned();
    assert_eq!(handoff, format!("worker/cron-far@{TASK}"));
    let checkpoint = push_checkpoint(w.directory.path(), &handoff);
    w.apply("take-b", "cron-far", json!({"operation":"take","task":SECOND,"expected":w.basis_for(SECOND)}));
    let opening = w.show()["comments"].as_array().unwrap().iter().find(|c| c["thread"] == SECOND).unwrap().clone();
    w.read_message("cron-far", opening["id"].as_str().unwrap(), opening["body"].as_str().unwrap());
    let second = task(&w.show(), SECOND)["current_sortie"].clone();
    w.apply("wait-b", "cron-far", json!({"operation":"wait","task":SECOND,"expected":w.basis_for(SECOND),"sortie":second,"reason":"The commander decides","resume_when":"The commander answers","uncertain":false}));
    let now = time();
    set(&w, "silence_since", now - 120 * MINUTE);
    set(&w, "heard_session_cron-far", now - 60 * MINUTE);
    until("the running task to return", || (task(&w.show(), TASK)["state"]["phase"] == "ready").then_some(()));
    one_pass(&w);
    let view = w.show();
    assert_eq!(thread(&view, TASK)["session"], MAIN);
    assert_eq!(task(&view, SECOND)["state"]["phase"], "waiting", "a wait holds until its answer");
    assert_eq!(thread(&view, SECOND)["session"], "cron-far");
    let words = said(&view, TASK);
    assert!(words.len() == 1 && words[0].contains("cron-far has been silent"), "{words:?}");
    assert!(words[0].contains(&format!("Continue from origin {handoff} at {}", checkpoint.trim())), "the comment names the pushed handoff ref: {words:?}");
    w.apply("answer-b", "commander", json!({"operation":"comment","thread":SECOND,"body":"Decided: go ahead."}));
    until("the answered wait and its conversation to return", || {
        let view = w.show();
        (task(&view, SECOND)["state"]["phase"] == "ready" && thread(&view, SECOND)["session"] == MAIN).then_some(())
    });
    let view = w.show();
    let grant = view["grants"].as_array().unwrap().iter().find(|g| g["id"] == "cron-far-grant").unwrap().clone();
    assert!(grant["revoked_at"].is_null(), "the machine's standing grant stays");
    set(&w, "heard_session_cron-far", time());
    w.apply("take-c", "cron-far", json!({"operation":"take","task":THIRD,"expected":w.basis_for(THIRD)}));
    assert_eq!(task(&w.show(), THIRD)["state"]["phase"], "running");
    super::retire::report(&w, "cron-far", THIRD);
    set(&w, "heard_session_cron-far", time() - 60 * MINUTE);
    until("the reported task's conversation to return", || (thread(&w.show(), THIRD)["session"] == MAIN).then_some(()));
    assert_eq!(task(&w.show(), THIRD)["state"]["phase"], "reported");
    w.apply("cron-near", "commander", json!({"operation":"register","session":"cron-near","engine":"codex","provider_session":"cron-near","label":"cron-near"}));
    assert!(Command::new(env!("CARGO_BIN_EXE_ac")).args(["workspace", "key"]).arg(&w.store).arg("cron-near").output().unwrap().status.success());
    let before = time();
    let near = fs::read_to_string(w.credential("cron-near")).unwrap();
    let (status, body) = get(&w, near.trim(), "heard", "");
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    assert!(get_ms(&w, "heard_session_cron-near").is_some_and(|at| at >= before), "the ping is recorded before it is answered");
    w.apply("cron-held", "commander", json!({"operation":"register","session":"cron-held","engine":"codex","provider_session":"cron-held","label":"cron-held"}));
    assert!(Command::new(env!("CARGO_BIN_EXE_ac")).args(["workspace", "key"]).arg(&w.store).arg("cron-held").output().unwrap().status.success());
    let held = fs::read_to_string(w.credential("cron-held")).unwrap();
    let writer = seat_state(&w);
    writer.execute_batch("BEGIN IMMEDIATE").unwrap();
    assert_eq!(get(&w, held.trim(), "heard", "").0, 503, "a ping that cannot be recorded is not answered as heard");
    writer.execute_batch("COMMIT").unwrap();
    assert_eq!(get(&w, held.trim(), "heard", "").0, 200);
    assert!(get_ms(&w, "heard_session_cron-held").is_some());
}

#[test]
fn a_short_configured_threshold_keeps_a_live_cron_turn_and_still_expires_silence() {
    let w = silent_controller_with(&[], &["second"], Some("120"));
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("cron-far", "commander", json!({"operation":"register","session":"cron-far","engine":"claude","provider_session":"cron-far","label":"cron-far"}));
    w.apply("cron-far-grant", "commander", json!({"operation":"grant","session":"cron-far","scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Standing member"}));
    assert!(Command::new(env!("CARGO_BIN_EXE_ac")).args(["workspace", "key"]).arg(&w.store).arg("cron-far").output().unwrap().status.success());
    w.apply("take-a", "cron-far", json!({"operation":"take","task":TASK,"expected":w.basis_for(TASK)}));
    let now = time();
    set(&w, "silence_since", now - 120 * MINUTE);
    set(&w, "heard_session_cron-far", now - 3 * MINUTE);
    one_pass(&w);
    let view = w.show();
    assert_eq!(task(&view, TASK)["state"]["phase"], "running", "a live standing turn under a configured 120s threshold keeps its task");
    assert_eq!(thread(&view, TASK)["session"], "cron-far");
    assert!(said(&view, TASK).is_empty(), "{:?}", said(&view, TASK));
    git(&w.directory.path().join("controller-project"), &["remote", "add", "origin", "./missing-private-token"]);
    set(&w, "heard_session_cron-far", now - 22 * MINUTE);
    until("the silent standing turn and its route to return", || {
        let view = w.show();
        (task(&view, TASK)["state"]["phase"] == "ready" && thread(&view, TASK)["session"] == MAIN && !said(&view, TASK).is_empty()).then_some(())
    });
    let view = w.show();
    assert_eq!(thread(&view, TASK)["session"], MAIN);
    let words = said(&view, TASK);
    assert!(words[0].contains("cron-far has been silent"), "{words:?}");
    assert!(words[0].ends_with(&format!("Checkpoint unverified: origin could not be read. Check locally on the controller with `git ls-remote origin refs/heads/worker/cron-far@{TASK}`.")), "{words:?}");
}

#[test]
fn a_peer_fenced_by_an_interrupted_pass_is_finished_although_its_host_is_heard_again() {
    let w = silent_controller(&["fixture"], &[]);
    let peer = Peer::new(&w);
    switch(&w, "on", true, &[], 0);
    peer.stand.set(vec![peer.shell()]);
    let name = peer.step(&w)["reserve"]["name"].as_str().unwrap().to_owned();
    fs::write(peer.slot().join("tree/.worker/.ac/agent"), "123").unwrap();
    peer.stand.set(vec![super::pane("%5", "codex", "native-a", "running", json!({"pid":123,"started":6,"cwd":peer.slot(),"task":{"finished_at":1}}))]);
    assert_eq!(peer.follow(&w)["act"], "register");
    w.apply("take", &name, json!({"operation":"take","task":TASK,"expected":w.basis_for(TASK)}));
    let now = time();
    set(&w, "silence_since", now - 120 * MINUTE);
    set(&w, "heard_host_fixture", now);
    set(&w, &format!("heard_session_{name}"), now);
    w.apply("fence", "commander", json!({"operation":"revoke","grant":format!("{name}-grant"),"reason":"fixture went silent"}));
    until("the fenced reservation to end", || ledger(&w).iter().any(|(n, _, s)| *n == name && s == "finished").then_some(()));
    let view = w.show();
    assert_eq!(task(&view, TASK)["state"]["phase"], "ready");
    assert_eq!(thread(&view, TASK)["session"], MAIN);
    let words = said(&view, TASK);
    assert!(words.len() == 1 && words[0].contains("since before this controller fenced it"), "{words:?}");
}

#[test]
fn a_held_notice_is_posted_only_when_the_server_stored_its_revision() {
    let w = silent_controller(&[], &["second"]);
    w.apply("stored-revision", "commander", json!({"operation":"comment","thread":TASK,"body":"A request the server stored."}));
    seat_state(&w).execute_batch(&format!(
        "CREATE TABLE IF NOT EXISTS silence_held_notices(task TEXT PRIMARY KEY, revision TEXT NOT NULL, body TEXT NOT NULL) STRICT;
         INSERT INTO silence_held_notices VALUES('{TASK}','stored-revision','Held notice for a stored revision.'),
           ('{SECOND}','never-stored-revision','Held notice for a revision the server never stored.');"
    )).unwrap();
    until("the held notices to settle", || {
        let left: i64 = seat_state(&w).query_row("SELECT count(*) FROM silence_held_notices", [], |r| r.get(0)).unwrap();
        (left == 0).then_some(())
    });
    let view = w.show();
    assert_eq!(said(&view, TASK).last().map(String::as_str), Some("Held notice for a stored revision."));
    assert!(said(&view, SECOND).iter().all(|body| !body.starts_with("Held notice")), "{:?}", said(&view, SECOND));
}
