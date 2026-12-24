use super::super::{
    delivery::{Overlord, pane},
    success,
};
use super::Workspace;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    time::UNIX_EPOCH,
};

const TASK: &str = "ws-request-task";
const SECOND: &str = "ws-second-task";
const THIRD: &str = "ws-third-task";
const MAIN: &str = "z-main";

#[path = "peer_routes.rs"]
mod routes;
use routes::{get, observed};

#[path = "peer_retire.rs"]
mod retire;

#[path = "peer_exit_draft.rs"]
mod exit_draft;
#[path = "peer_network.rs"]
mod network;

fn time() -> u64 {
    UNIX_EPOCH.elapsed().unwrap().as_millis() as u64
}

fn git(project: &Path, args: &[&str]) {
    let identity = ["-c", "user.name=F", "-c", concat!("user.email=f@", "example.invalid")];
    let mut git = Command::new("git");
    git.arg("-C").arg(project).args(identity).args(args);
    assert!(git.status().unwrap().success());
}

/// A controller with a bound main, ready tasks and a roster naming the peers.
fn controller(peers: &[&str], more: &[&str]) -> Workspace {
    let mut w = Workspace::empty();
    w.start();
    w.apply("main", "commander", json!({"operation":"register","session":MAIN,"engine":"claude","provider_session":"main","label":MAIN}));
    let key = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "key"])
        .arg(&w.store)
        .arg(MAIN)
        .output();
    assert!(key.unwrap().status.success());
    w.apply("request", "commander", json!({"operation":"open","title":"Peer work","body":"Take it.","requirements":"Reports.","consumer":"commander","session":null}));
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("commission","commander",json!({"operation":"commission","role":"main","sessions":[MAIN],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"Fixture main"}));
    w.apply("bind",MAIN,json!({"operation":"bind","commission":"commission","generation":0,"session":MAIN,"reason":"Fixture main","evidence":[{"reference":"fixture","observation":"Main is registered"}]}));
    for key in more {
        w.apply(key, "commander", json!({"operation":"open","title":"More peer work","body":"Take it too.","requirements":"Reports.","consumer":"commander","session":null}));
    }
    roster(&w, peers);
    w
}

fn roster(w: &Workspace, peers: &[&str]) {
    fs::write(
        w.store.join("worker-local.json"),
        json!([{"host":"controller","checked_at":time(),"agents":{}},peers]).to_string(),
    )
    .unwrap();
}

fn switch(w: &Workspace, key: &str, enabled: bool, skip: &[&str], expected: u64) {
    w.apply(key,"commander",json!({"operation":"seat_loop","enabled":enabled,"skip":skip,"reason":"Fixture switch","expected":expected}));
}

/// The command a peer's SSH key would be restricted to, run here as a child process.
fn host_command(w: &Workspace, host: &str) -> Vec<String> {
    let root = w.directory.path();
    vec![
        "/usr/bin/env".into(),
        format!("AC_SLOTS={}", root.join("slots").display()),
        "AC_SLOT_COUNT=5".into(),
        env!("CARGO_BIN_EXE_ac").into(),
        "worker".into(),
        "pull".into(),
        w.store.display().to_string(),
        w.endpoint.clone(),
        "--host".into(),
        host.into(),
    ]
}

fn host(w: &Workspace, host: &str, request: &Value) -> Child {
    let command = host_command(w, host);
    let mut child = Command::new(&command[0])
        .args(&command[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(request.to_string().as_bytes()).unwrap();
    drop(input);
    child
}

fn answer(w: &Workspace, name: &str, request: Value) -> Value {
    success(host(w, name, &request).wait_with_output().unwrap())
}

fn refused(w: &Workspace, name: &str, request: Value) -> String {
    let out = host(w, name, &request).wait_with_output().unwrap();
    assert!(!out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[path = "peer_offers.rs"]
mod offers;
use offers::{discover, ledger, nominate, thread};

#[test]
fn a_bad_main_credential_names_the_command_that_creates_it() {
    let w = controller(&["peer-b"], &[]);
    let path = w.credential(MAIN);
    let create = format!("`ac workspace key {} {MAIN}`", w.store.canonicalize().unwrap().display());
    for (content, says) in [(None, "does not exist"), (Some("someone:else"), "move it aside")] {
        fs::remove_file(&path).unwrap_or_default();
        if let Some(content) = content {
            fs::write(&path, content).unwrap();
        }
        let error = refused(&w, "peer-b", discover("peer-b"));
        assert!(error.contains(says), "{error}");
        assert!(error.replace(&w.store.display().to_string(), &w.store.canonicalize().unwrap().display().to_string()).contains(&create), "{error}");
    }
}

#[test]
fn two_hosts_reserve_one_task_once_and_only_the_owner_finishes_it() {
    let w = controller(&["peer-b", "peer-c"], &[]);
    assert_eq!(answer(&w, "peer-b", discover("peer-b"))["act"], "idle", "the switch is off");
    switch(&w, "on", true, &["muse@peer-b"], 0);
    // A forced command installed with a key still works; the path is never read.
    let mut old = host_command(&w, "peer-b");
    old.insert(old.len() - 2, "/no/such/former-main.key".into());
    let mut child = Command::new(&old[0])
        .args(&old[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let request = discover("peer-b").to_string();
    child.stdin.take().unwrap().write_all(request.as_bytes()).unwrap();
    assert_eq!(success(child.wait_with_output().unwrap())["act"], "offers");
    refused(&w, "peer-b", discover("peer-c"));
    refused(&w, "peer-x", discover("peer-x"));
    // Both answer at once for the one ready task; the controller seat lock serializes them.
    let list = answer(&w, "peer-b", discover("peer-b"));
    assert_eq!(list, answer(&w, "peer-c", discover("peer-c")));
    let claim = |host| nominate(discover(host), &list["offers"][0]);
    let (b, c) = (host(&w, "peer-b", &claim("peer-b")), host(&w, "peer-c", &claim("peer-c")));
    let (b, c) = (success(b.wait_with_output().unwrap()), success(c.wait_with_output().unwrap()));
    let acts = [b["act"].as_str().unwrap(), c["act"].as_str().unwrap()];
    assert!(acts == ["reserved", "idle"] || acts == ["idle", "reserved"], "{b} {c}");
    let (winner, other, won) = if acts[0] == "reserved" { ("peer-b", "peer-c", b) } else { ("peer-c", "peer-b", c) };
    assert_eq!(won["task"], TASK);
    assert_eq!(won["skip"].as_array().unwrap().contains(&json!("muse")), winner == "peer-b", "{won}");
    assert_eq!(answer(&w, other, claim(other))["reason"], "stale");
    let phase = || {
        let reply = answer(&w, other, discover(other));
        assert_eq!(reply["held"].as_array().unwrap().len(), 1, "{reply}");
        reply["held"][0]["phase"].clone()
    };
    assert_eq!(phase(), "reserved");
    let name = won["name"].as_str().unwrap().to_owned();
    assert_eq!(answer(&w, other, discover(other))["act"], "idle", "the loser asks again and stays idle");
    // A lost reply is recovered by asking again: the same reservation comes back.
    assert_eq!(answer(&w, winner, discover(winner))["name"], name);
    let hand = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "start"])
        .arg(&w.store)
        .arg(&w.endpoint)
        .arg(w.credential(MAIN))
        .args(["by-hand", TASK, "codex", "%1"])
        .env("HOME", w.directory.path())
        .env("AC_SLOTS", w.directory.path().join("slots"))
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&hand.stderr).contains("already holds a slot"), "{hand:?}");
    // Another host can neither register nor finish it, and a live pane cannot finish.
    let register = |agent: &str| json!({"op":"register","name":name,"agent":agent,"provider_session":"native-peer"});
    assert_eq!(answer(&w, other, register("codex"))["act"], "refused");
    refused(&w, other, json!({"op":"finish","name":name,"gone":true}));
    refused(&w, winner, json!({"op":"finish","name":name,"gone":false}));
    // A skipped CLI is refused; replay of a finished registration precedes every gate.
    switch(&w, "skip", true, &[&format!("codex@{winner}")], 1);
    assert_eq!(answer(&w, winner, register("codex"))["act"], "refused", "skipped on this host");
    switch(&w, "unskip", true, &[&format!("codex@{other}")], 2); // The other host only.
    let first = answer(&w, winner, register("codex"));
    assert_eq!(first["act"], "registered");
    assert_eq!(phase(), "started");
    let key = first["key"].as_str().unwrap();
    assert!(key.starts_with(&format!("{name}:")));
    switch(&w, "off", false, &[], 3);
    assert_eq!(answer(&w, winner, register("codex"))["key"], key, "replay after the switch went off");
    assert_eq!(answer(&w, winner, register("claude"))["act"], "refused", "another CLI under the name");
    let view = w.show();
    assert_eq!(thread(&view, TASK)["session"], name);
    assert!(w.credential(&name).exists());
    let fact = |field: &str| observed(&w, &name, TASK)[field].clone();
    let task_phase = view["journal"]["tasks"].as_array().unwrap().iter().find(|t| t["id"] == TASK).unwrap()["state"]["phase"].clone();
    assert_eq!(observed(&w, &name, TASK), json!({"grant":true,"taken":false,"reported":false,"assigned":true,"routed":true,"phase":task_phase,"provider_session":"native-peer"}), "registered and waiting");
    let absent = json!({"grant":true,"taken":false,"reported":false,"assigned":false,"routed":false,"phase":null,"provider_session":"native-peer"});
    assert_eq!(observed(&w, &name, "ws-absent-task"), absent, "an absent task gives false facts");
    w.apply("old-take", &name, json!({"operation":"take","task":TASK,"expected":w.basis_for(TASK)}));
    assert_eq!(fact("taken"), true);
    assert_eq!(phase(), "taken");
    // Main takes the conversation back to itself; a late replay does not take it again.
    let mine = thread(&view, TASK);
    w.apply("back", MAIN, json!({"operation":"return_thread","thread":TASK,"generation":mine["generation"],"session":name}));
    assert_eq!(thread(&w.show(), TASK)["session"], MAIN);
    // Reclaimed: the conversation left, the unreported take is still seen.
    assert_eq!((fact("assigned"), fact("taken"), fact("reported")), (json!(false), json!(true), json!(false)));
    assert_eq!(answer(&w, winner, register("codex"))["act"], "refused");
    assert_eq!(thread(&w.show(), TASK)["session"], MAIN);
    let view = w.show();
    // Main moves the conversation elsewhere; a late replay never takes it back, nor does finish.
    w.apply("other", "commander", json!({"operation":"register","session":"other","engine":"codex","provider_session":"other-native","label":"other"}));
    let moved = thread(&view, TASK);
    w.apply("move", MAIN, json!({"operation":"assign","thread":TASK,"generation":moved["generation"],"expected":moved["basis"]["task"]["expected"],"session":"other","reason":"Main moved it"}));
    assert_eq!(answer(&w, winner, register("codex"))["act"], "refused");
    assert_eq!(thread(&w.show(), TASK)["session"], "other");
    assert!(Command::new(env!("CARGO_BIN_EXE_ac")).args(["workspace", "key"]).arg(&w.store).arg("other").output().unwrap().status.success());
    assert_eq!(observed(&w, "other", TASK)["grant"], false, "a live key without its grant");
    w.apply("grant-other", "commander", json!({"operation":"grant","session":"other","scope":{"kind":"target","key":format!("task:{TASK}")},"capabilities":["work"],"source":view["comments"][0]["source"],"reason":"Replacement worker"}));
    w.apply("successor", "other", json!({"operation":"take","task":TASK,"expected":w.basis_for(TASK)}));
    let task = |v: &Value| v["journal"]["tasks"].as_array().unwrap().iter().find(|t| t["id"] == TASK).unwrap().clone();
    let successor = task(&w.show())["current_sortie"].clone();
    assert!(successor.is_string());
    w.reject("late-take", &name, json!({"operation":"take","task":TASK,"expected":w.basis_for(TASK)}));
    // Each key reads only its own session: a named session in the query changes nothing.
    let theirs = observed(&w, "other", TASK);
    assert_eq!((theirs["taken"].clone(), theirs["assigned"].clone(), theirs["provider_session"].clone()), (json!(true), json!(true), json!("other-native")));
    let other_key = fs::read_to_string(w.credential("other")).unwrap();
    let (_, named) = get(&w, &other_key, &format!("worker-facts?task={TASK}&session={name}"), "");
    assert_eq!(serde_json::from_slice::<Value>(&named).unwrap(), theirs);
    assert_eq!(get(&w, "", &format!("worker-facts?task={TASK}"), "").0, 401);
    // Observing this worker costs the same as another conversation grows.
    let mine = fs::read_to_string(w.credential(&name)).unwrap();
    let small = get(&w, &mine, &format!("worker-facts?task={TASK}"), "").1;
    // The previous owner sees its old take but no facts about the successor.
    let detached = json!({"grant":true,"taken":true,"reported":false,"assigned":false,"routed":false,"phase":task(&w.show())["state"]["phase"],"provider_session":"native-peer"});
    assert_eq!(serde_json::from_slice::<Value>(&small).unwrap(), detached);
    w.apply("second", "commander", json!({"operation":"open","title":"Other work","body":"Busy.","requirements":"Reports.","consumer":"commander","session":null}));
    w.apply("comment", "commander", json!({"operation":"comment","thread":SECOND,"body":"Another task progressed."}));
    assert_eq!(get(&w, &mine, &format!("worker-facts?task={TASK}"), "").1, small);
    // The owner finishes once its pane is gone: grant and key go back, the moved route stays.
    let finish = json!({"op":"finish","name":name,"gone":true});
    let before_finish = fs::read_to_string(w.credential(&name)).unwrap();
    assert_eq!(answer(&w, winner, finish.clone())["act"], "finished");
    // Finished: the deleted key is refused, so a stale peer copy errs as /state did.
    assert_eq!(get(&w, &before_finish, &format!("worker-facts?task={TASK}"), "").0, 401);
    assert_eq!(get(&w, &before_finish, "state", "").0, 401);
    assert_eq!(answer(&w, winner, finish)["act"], "finished", "a lost finish reply replays");
    let view = w.show();
    assert_eq!(thread(&view, TASK)["session"], "other");
    assert_eq!(task(&view)["current_sortie"], successor);
    assert_eq!(task(&view)["state"]["phase"], "running");
    let grant = view["grants"].as_array().unwrap().iter().find(|g| g["id"] == format!("{name}-grant")).unwrap().clone();
    assert!(!grant["revoked_at"].is_null());
    assert_eq!(grant["revocation_reason"], "The peer worker session ended");
    // A revoked grant still counts while the key lives, as in /state.
    let source = view["comments"][0]["source"].clone();
    w.apply("other-grant", "commander", json!({"operation":"grant","session":"other","scope":{"kind":"target","key":format!("task:{TASK}")},"capabilities":["work"],"source":source,"reason":"Revoked below"}));
    w.apply("other-revoke", "commander", json!({"operation":"revoke","grant":"other-grant","reason":"Main revoked it"}));
    assert_eq!(observed(&w, "other", TASK)["grant"], true);
    assert!(!w.credential(&name).exists());
    assert!(ledger(&w).iter().any(|(n, h, s)| *n == name && h == winner && s == "finished"));
}

fn restart(w: &mut Workspace) {
    w.stop();
    w.start();
    // The controller now sees the peer daemon as local. Wait for its startup survey before restoring the roster.
    super::super::delivery::until("startup survey", || {
        let survey: Value = serde_json::from_slice(&fs::read(w.store.join("worker-local.json")).ok()?).ok()?;
        (survey[0]["host"] == "fixture").then_some(())
    });
    roster(w, &["fixture"]);
}

struct Peer {
    root: PathBuf,
    store: PathBuf,
    stand: Overlord,
    capacity: std::cell::Cell<&'static str>,
}

impl Peer {
    fn new(w: &Workspace) -> Self {
        let root = w.directory.path().join("peer");
        let project = root.join("project");
        fs::create_dir_all(&project).unwrap();
        fs::create_dir_all(root.join("bin")).unwrap();
        git(&project, &["init", "--quiet"]);
        git(&project, &["commit", "--quiet", "--allow-empty", "--message", "First"]);
        // Discovery needs only an executable on PATH; the tests never run codex.
        crate::fixture::executable::script(root.join("bin/codex"), "exit 0\n");
        // Before an OpenCode start its pinned models must be listed.
        crate::seat_tick_test::discovery::fake(&root.join("bin/opencode"));
        fs::write(root.join("repositories.json"), json!({"ac": project}).to_string()).unwrap();
        fs::write(root.join("loadavg"), "0.01 0.01 0.01 1/100 1\n").unwrap();
        fs::create_dir_all(root.join("codex-home")).unwrap();
        fs::write(root.join("codex-home/auth.json"), json!({"tokens":{"account_id":"account-private"}}).to_string()).unwrap();
        super::super::delivery::worker_helpers::opencode_login(&root.join("home"));
        // The peer's own Overlord; the controller already serves without one.
        let stand = Overlord::start(w, vec![]);
        stand.extensions(vec![
            json!({"id":"codex","kind":"agent","builtin":true,"enabled":true,"missing_requires":[]}),
            json!({"id":"opencode","kind":"agent","builtin":true,"enabled":true,"missing_requires":[]}),
        ]);
        let now = time();
        stand.quotas(json!({"accounts":[
            {"id":"codex:1a40d318853e04e906f7","provider":"codex","updated_at":now,"windows":[{"remaining":75}]},
            {"id":"go:1a40d318853e04e906f7","provider":"go","updated_at":now,"windows":[{"label":"5h","remaining":70},{"label":"7d","remaining":30},{"label":"month","remaining":50}]}]}));
        Self { store: root.join("store"), root, stand, capacity: std::cell::Cell::new("5") }
    }

    fn tick(&self, w: &Workspace) -> Output {
        self.spawn(w).wait_with_output().unwrap()
    }

    fn spawn(&self, w: &Workspace) -> Child {
        self.worker(w)
            .arg("peer")
            .arg(&self.store)
            .arg(&w.endpoint)
            .arg("%1")
            .arg("--")
            .args(network::command(self, w))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    }

    fn worker(&self, w: &Workspace) -> Command {
        let path = std::env::var("PATH").unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
        command.arg("worker")
            .envs(network::trace(self))
            .env("AC_OVERLORD", fs::read_to_string(w.directory.path().join("overlord")).unwrap())
            .env("AC_SLOTS", self.root.join("slots"))
            .env("AC_SLOT_COUNT", self.capacity.get())
            .env("AC_REPOSITORIES", self.root.join("repositories.json"))
            .env("AC_WORKER_LOADAVG_FILE", self.root.join("loadavg"))
            .env("HOME", self.root.join("home"))
            .env("CODEX_HOME", self.root.join("codex-home"))
            .env_remove("AC_WORKER_AGENTS")
            .env("PATH", format!("{}:{path}", self.root.join("bin").display()));
        command
    }

    fn step(&self, w: &Workspace) -> Value {
        let out = self.tick(w);
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        serde_json::from_slice(&out.stdout).unwrap()
    }

    /// One tick's entry for the worker it followed first.
    fn follow(&self, w: &Workspace) -> Value {
        self.step(w)["workers"][0].clone()
    }

    fn slot(&self) -> PathBuf {
        self.root.join("slots/1")
    }

    fn shell(&self) -> Value {
        let slot = self.slot();
        pane("%5", "shell", "", "running", json!({"pid":77,"started":5,"cwd":slot}))
    }
}

#[test]
fn a_peer_starts_codex_and_then_opencode_through_report_and_release() {
    let mut w = controller(&["fixture"], &["second", "third"]);
    w.apply("queued", MAIN, json!({"operation":"comment","thread":THIRD,"body":"Queued for the next seat."}));
    let peer = Peer::new(&w);
    peer.stand.set(vec![peer.shell()]);
    assert_eq!(peer.step(&w)["act"], "idle", "the switch is off");
    switch(&w, "on", true, &[], 0);
    // Two overlapping ticks on one peer: the replayed reservation opens one window.
    let (first, second) = (peer.spawn(&w), peer.spawn(&w));
    let both: Vec<Value> = [first, second].into_iter().map(|c| success(c.wait_with_output().unwrap())).collect();
    assert_eq!(peer.stand.posts(201).len(), 1, "{both:?}");
    let started = both.iter().find(|r| r["act"] == "started").unwrap()["reserve"].clone();
    assert_eq!((started["act"].clone(), started["task"].clone(), started["agent"].clone()), (json!("started"), json!(TASK), json!("codex")), "{started}");
    let name = started["name"].as_str().unwrap().to_owned();
    let entered = peer.stand.posts(200);
    assert!(entered[0]["text"].as_str().unwrap().ends_with(&format!("worker enter {name}")));
    let files = peer.slot().join("tree/.worker/.ac");
    let prompt = fs::read_to_string(files.join("prompt.txt")).unwrap();
    let kept = peer.store.canonicalize().unwrap().join(format!("credentials/{name}.key"));
    assert!(prompt.contains(&format!("KEY is {}", kept.display())), "{prompt}");
    assert!(!prompt.contains(&w.store.display().to_string()), "no controller path reaches the peer");
    // The CLI waits for its key until overlord names its session; then the controller registers it.
    let unseen = peer.step(&w);
    assert_eq!((unseen["workers"][0]["act"].clone(), unseen["reserve"]["act"].clone()), (json!("wait"), json!("following")), "{unseen}");
    assert_eq!(peer.stand.posts(201).len(), 1, "a replayed reservation opens no second window");
    fs::write(files.join("agent"), "123").unwrap();
    // A folder trust dialog before any session id becomes one commander question.
    peer.stand.set(vec![pane("%5", "codex", "", "running", json!({"pid":123,"started":6,"cwd":peer.slot(),"session_id":null}))]);
    peer.stand.screen("Do you trust this folder?");
    assert_eq!(peer.follow(&w)["act"], "wait");
    assert_eq!(peer.follow(&w)["act"], "wait", "asked once");
    let trust: Vec<_> = w.show()["questions"].as_array().unwrap().iter().filter(|q| q["id"].as_str().unwrap().starts_with("trust-")).cloned().collect();
    assert_eq!(trust.len(), 1);
    assert_eq!(trust[0]["thread"], TASK);
    assert!(trust[0]["body"].as_str().unwrap().contains(&name));
    peer.stand.screen("");
    let running = |state: &str, finished: Value| pane("%5", "codex", "native-peer", state, json!({"pid":123,"started":6,"cwd":peer.slot(),"task":{"finished_at":finished}}));
    peer.stand.set(vec![running("running", Value::Null)]);
    assert_eq!(peer.follow(&w)["act"], "register");
    assert_eq!(fs::read_to_string(&kept).unwrap(), fs::read_to_string(w.credential(&name)).unwrap());
    let session = w.show()["sessions"].as_array().unwrap().iter().find(|s| s["id"] == name).unwrap().clone();
    assert_eq!((session["engine"].clone(), session["provider_session"].clone()), (json!("codex"), json!("native-peer")));
    let registered = routes::machine(&w, "codex");
    assert!(registered["last"].is_null());
    let working = peer.step(&w);
    assert_eq!((working["workers"][0]["act"].clone(), working["reserve"]["act"].clone()), (json!("wait"), json!("busy")), "an unreported worker occupies its host: {working}");
    // Use the snapshot the peer can actually read before take.
    let view = success(Command::new(env!("CARGO_BIN_EXE_ac")).args(["workspace","show",&w.endpoint]).arg(&kept).output().unwrap());
    let assigned = thread(&view, TASK);
    assert_eq!(assigned["session"], name);
    w.apply("peer-take", &name, json!({"operation":"take","task":TASK,"expected":assigned["basis"]["task"]["expected"]}));
    let sortie = w.show()["journal"]["tasks"].as_array().unwrap().iter().find(|t| t["id"] == TASK).unwrap()["current_sortie"].clone();
    use super::super::delivery::worker_helpers::{age_started, main_pending};
    let finish = age_started(&w, &files, TASK);
    peer.stand.set(vec![running("idle", json!(finish))]);
    let observed_idle:Value=serde_json::from_slice(&peer.tick(&w).stdout).unwrap();
    assert_eq!(observed_idle["workers"][0]["standing"],"stalled");
    assert_eq!(main_pending(&w, TASK), 0, "the trust question still needs an answer");
    let held = w.show()["questions"].as_array().unwrap().iter().find(|q| q["id"] == trust[0]["id"]).unwrap().clone();
    w.apply("trusted","commander",json!({"operation":"answer","thread":TASK,"question":held["id"],"basis":held["response_basis"],"body":"Resolved"}));
    assert_eq!(main_pending(&w, TASK), 1, "main can now check the idle worker");
    w.read_message(&name,"trusted","Resolved");
    w.apply("peer-report", &name, json!({"operation":"report","task":TASK,"expected":w.basis_for(TASK),"sortie":sortie,"summary":"A peer started me.","evidence":[{"reference":"fixture","observation":"Reported from the peer"}]}));
    assert_eq!(observed(&w, &name, TASK)["reported"], true);
    assert_eq!(main_pending(&w, TASK), 1, "only the report remains");
    routes::check_delivery(&w, TASK);
    // A network hold still permits exit, close and release.
    fs::write(peer.store.join("network-hold"), "").unwrap();
    peer.stand.set(vec![running("idle", json!(1))]);
    assert_eq!(peer.follow(&w)["act"], "exit");
    assert!(files.join("exit").exists());
    peer.stand.set(vec![peer.shell()]);
    assert_eq!(peer.follow(&w)["act"], "close");
    peer.stand.set(vec![]);
    let released = peer.step(&w);
    assert_eq!((released["workers"][0]["act"].clone(), released["reserve"]["act"].clone()), (json!("release"), json!("network_hold")), "{released}");
    fs::remove_file(peer.store.join("network-hold")).unwrap();
    let view = w.show();
    assert_eq!(thread(&view, TASK)["session"], MAIN);
    // Settle the returned answer before testing an unrelated delivery on the next take.
    w.apply("trust-complete",MAIN,json!({"operation":"comment","thread":TASK,"body":"The worker read the trust answer and reported."}));
    let task = view["journal"]["tasks"].as_array().unwrap().iter().find(|t| t["id"] == TASK).unwrap().clone();
    assert_eq!(task["state"]["phase"], "reported");
    assert_eq!(task["sorties"].as_array().unwrap().len(), 1);
    assert_eq!(task["sorties"][0]["owner"], name);
    assert_eq!(task["reports"][0]["actor"], name);
    assert!(!kept.exists() && !w.credential(&name).exists());
    assert!(ledger(&w).iter().any(|(n, h, s)| *n == name && h == "fixture" && s == "finished"));
    assert_eq!(routes::machine(&w, "codex")["last"]["seat_start"], json!(true), "a finished start keeps its delivery");
    let slots: Value = serde_json::from_slice(&Command::new(env!("CARGO_BIN_EXE_ac")).args(["slot", "list"]).env("AC_SLOTS", peer.root.join("slots")).output().unwrap().stdout).unwrap();
    assert!(slots["slots"].as_array().unwrap().iter().all(|s| s["owner"].is_null()), "{slots}");
    // The next reservation rotates to OpenCode, which runs through report and release too.
    let tree = peer.slot().join("tree");
    let go_shell = pane("%5", "shell", "", "running", json!({"pid":78,"started":7,"cwd":tree}));
    peer.stand.set(vec![go_shell.clone()]);
    let next = peer.step(&w)["reserve"].clone();
    assert_eq!((next["act"].clone(), next["task"].clone(), next["agent"].clone()), (json!("started"), json!(SECOND), json!("opencode")), "{next}");
    let go = next["name"].as_str().unwrap().to_owned();
    // The peer records the installation pair, free first, with Go opened by its positive balance.
    let record: Value = serde_json::from_slice(&fs::read(tree.join(".worker/.ac/worker.json")).unwrap()).unwrap();
    assert_eq!((record["model"].clone(), record["go_model"].clone(), record["go_fallback"].clone()), (json!("opencode/custom-free"), json!("opencode-go/custom"), json!(true)), "{record}");
    fs::write(tree.join(".worker/.ac/agent"), "124").unwrap();
    let opencode = |state: &str, finished: Value| pane("%5", "opencode", "native-go", state, json!({"pid":124,"started":8,"cwd":tree,"task":{"finished_at":finished}}));
    peer.stand.set(vec![opencode("running", Value::Null)]);
    assert_eq!(peer.follow(&w)["act"], "register");
    let session = w.show()["sessions"].as_array().unwrap().iter().find(|s| s["id"] == go).unwrap().clone();
    assert_eq!((session["engine"].clone(), session["provider_session"].clone()), (json!("opencode"), json!("native-go")));
    w.apply("go-take", &go, json!({"operation":"take","task":SECOND,"expected":w.basis_for(SECOND)}));
    // A controller restart can deliver this input during the invalid-limit checks.
    w.read_message(&go, "second", "Take it too.");
    super::super::delivery::worker_helpers::check_limits(&mut w, &peer.stand, Some(&go), restart, &files, opencode("idle", json!(1)), |w| peer.tick(w));
    let sortie = w.show()["journal"]["tasks"].as_array().unwrap().iter().find(|t| t["id"] == SECOND).unwrap()["current_sortie"].clone();
    switch(&w, "pause-again", false, &[], 1);
    w.apply("go-report", &go, json!({"operation":"report","task":SECOND,"expected":w.basis_for(SECOND),"sortie":sortie,"summary":"OpenCode on a peer.","evidence":[{"reference":"fixture","observation":"Reported from the peer"}]}));
    assert_eq!(routes::machine(&w, "opencode")["last"]["seat_start"], json!(true), "OpenCode's peer start is recorded too");
    peer.stand.set(vec![opencode("idle", json!(1))]);
    assert_eq!(peer.follow(&w)["act"], "exit");
    peer.stand.set(vec![go_shell]);
    assert_eq!(peer.follow(&w)["act"], "close");
    peer.stand.set(vec![]);
    assert_eq!(peer.follow(&w)["act"], "release");
    switch(&w, "resume-again", true, &[], 2);
    let view = w.show();
    assert_eq!(thread(&view, SECOND)["session"], MAIN);
    assert!(!w.credential(&go).exists());
    // A refused registration stops the waiting CLI and gives the reservation back.
    peer.stand.set(vec![peer.shell()]);
    let third = peer.step(&w)["reserve"].clone();
    assert_eq!((third["task"].clone(), third["agent"].clone()), (json!(THIRD), json!("codex")), "{third}");
    switch(&w, "off", false, &[], 3);
    fs::write(files.join("agent"), "125").unwrap();
    peer.stand.set(vec![pane("%5", "codex", "native-third", "running", json!({"pid":125,"started":9,"cwd":peer.slot(),"task":{"finished_at":null}}))]);
    let refusal = peer.follow(&w);
    assert!(refusal["says"].as_str().unwrap().contains("Refused by the controller"), "{refusal}");
    assert!(ledger(&w).iter().any(|(_, _, s)| s == "reserved"), "held until the pane is seen gone");
    peer.stand.set(vec![]);
    assert_eq!(peer.follow(&w)["act"], "release");
    assert!(ledger(&w).iter().all(|(_, _, s)| s == "finished"));
    assert_eq!(thread(&w.show(), THIRD)["session"], MAIN, "the refused worker was never assigned");
}
#[path = "peer_limit_test.rs"] #[rustfmt::skip] mod peer_limit_test;
