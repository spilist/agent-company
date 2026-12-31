use crate::{fixture::{git, now}, overlord::{Overlord, pane}, server::Workspace, success};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Child, Command, Output, Stdio},
};

pub(crate) const TASK: &str = "ws-request-task";
pub(crate) const SECOND: &str = "ws-second-task";
pub(crate) const THIRD: &str = "ws-third-task";
pub(crate) const MAIN: &str = "z-main";

/// A controller with a bound main, ready tasks and a roster naming the peers.
pub(crate) fn controller(peers: &[&str], more: &[&str]) -> Workspace {
    let mut w = Workspace::empty();
    w.start();
    w.apply("main", "commander", json!({"operation":"register","session":MAIN,"engine":"claude","provider_session":"main","label":MAIN}));
    w.issue_key(MAIN);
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

pub(crate) fn roster(w: &Workspace, peers: &[&str]) {
    fs::write(
        w.store.join("worker-local.json"),
        json!([{"host":"controller","checked_at":now(),"agents":{}},peers]).to_string(),
    )
    .unwrap();
}

pub(crate) fn switch(w: &Workspace, key: &str, enabled: bool, skip: &[&str], expected: u64) {
    w.apply(key,"commander",json!({"operation":"seat_loop","enabled":enabled,"skip":skip,"reason":"Fixture switch","expected":expected}));
}

/// The command a peer's SSH key would be restricted to, run here as a child process.
pub(crate) fn host_command(w: &Workspace, host: &str) -> Vec<String> {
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

pub(crate) fn host(w: &Workspace, host: &str, request: &Value) -> Child {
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

pub(crate) fn answer(w: &Workspace, name: &str, request: Value) -> Value {
    success(host(w, name, &request).wait_with_output().unwrap())
}

pub(crate) fn refused(w: &Workspace, name: &str, request: Value) -> String {
    let out = host(w, name, &request).wait_with_output().unwrap();
    assert!(!out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
    String::from_utf8_lossy(&out.stderr).into_owned()
}

pub(crate) fn discover(host: &str) -> Value {
    let at = now();
    json!({"op":"discover","free_slots":1,"survey":{"host":host,"checked_at":at,
        "agents":{"codex":{"profile":"recognized","observer":true,"configured":true,
        "quota":{"updated_at":at,"positive":true,"reset_at":null}}}}})
}

pub(crate) fn nominate(mut query: Value, row: &Value) -> Value {
    query["op"] = json!("reserve");
    query["choice"] = row.clone();
    query["repositories"] = json!(["ac"]);
    query
}

pub(crate) fn ledger(w: &Workspace) -> Vec<(String, String, String)> {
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

pub(crate) fn thread(view: &Value, task: &str) -> Value {
    view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task)
        .unwrap()
        .clone()
}

fn restricted_command(peer: &Peer, w: &Workspace) -> Vec<String> {
    let mut command = host_command(w, "fixture");
    if peer.root.join("change-path").exists() {
        command.splice(0..0, [
            "/bin/sh".into(), "-ec".into(), r#"
change=$1
shift
"$@"
if test -s "$change"; then : > "$change"; else : > "$0"; fi"#.into(),
            peer.store.join("network-hold").display().to_string(),
            peer.root.join("change-path").display().to_string(),
        ]);
    }
    command
}

// Git itself creates the restriction while preparing the worktree, after the reservation.
fn hold_trace(peer: &Peer) -> Option<(&'static str, PathBuf)> {
    peer.root.join("hold-on-git").exists().then(|| ("GIT_TRACE", peer.store.join("network-hold")))
}

pub(crate) fn restart(w: &mut Workspace) {
    w.stop();
    w.start();
    // The controller now sees the peer daemon as local. Wait for its startup survey before restoring the roster.
    crate::overlord::until("startup survey", || {
        let survey: Value = serde_json::from_slice(&fs::read(w.store.join("worker-local.json")).ok()?).ok()?;
        (survey[0]["host"] == "fixture").then_some(())
    });
    roster(w, &["fixture"]);
}

pub(crate) struct Peer {
    pub(crate) root: PathBuf,
    pub(crate) store: PathBuf,
    pub(crate) stand: Overlord,
    pub(crate) capacity: std::cell::Cell<&'static str>,
}

impl Peer {
    pub(crate) fn new(w: &Workspace) -> Self {
        let root = w.directory.path().join("peer");
        let project = root.join("project");
        fs::create_dir_all(&project).unwrap();
        fs::create_dir_all(root.join("bin")).unwrap();
        git(&project, &["init", "--quiet"]);
        git(&project, &["commit", "--quiet", "--allow-empty", "--message", "First"]);
        // Discovery needs only an executable on PATH; the tests never run codex.
        crate::fixture::executable::script(root.join("bin/codex"), "exit 0\n");
        // Before an OpenCode start its pinned models must be listed.
        crate::seat_discovery::fake(&root.join("bin/opencode"));
        fs::write(root.join("repositories.json"), json!({"ac": project}).to_string()).unwrap();
        fs::write(root.join("loadavg"), "0.01 0.01 0.01 1/100 1\n").unwrap();
        fs::create_dir_all(root.join("codex-home")).unwrap();
        fs::write(root.join("codex-home/auth.json"), json!({"tokens":{"account_id":"account-private"}}).to_string()).unwrap();
        crate::delivery::worker_helpers::opencode_login(&root.join("home"));
        // The peer's own Overlord; the controller already serves without one.
        let stand = Overlord::start(w, vec![]);
        stand.extensions(vec![
            json!({"id":"codex","kind":"agent","builtin":true,"enabled":true,"missing_requires":[]}),
            json!({"id":"opencode","kind":"agent","builtin":true,"enabled":true,"missing_requires":[]}),
        ]);
        let now = now();
        stand.quotas(json!({"accounts":[
            {"id":"codex:1a40d318853e04e906f7","provider":"codex","updated_at":now,"windows":[{"remaining":75}]},
            {"id":"go:1a40d318853e04e906f7","provider":"go","updated_at":now,"windows":[{"label":"5h","remaining":70},{"label":"7d","remaining":30},{"label":"month","remaining":50}]}]}));
        Self { store: root.join("store"), root, stand, capacity: std::cell::Cell::new("5") }
    }

    pub(crate) fn tick(&self, w: &Workspace) -> Output {
        self.spawn(w).wait_with_output().unwrap()
    }

    pub(crate) fn spawn(&self, w: &Workspace) -> Child {
        self.worker(w)
            .arg("peer")
            .arg(&self.store)
            .arg(&w.endpoint)
            .arg("%1")
            .arg("--")
            .args(restricted_command(self, w))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    }

    pub(crate) fn worker(&self, w: &Workspace) -> Command {
        let path = std::env::var("PATH").unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
        command.arg("worker")
            .envs(hold_trace(self))
            .env("AC_OVERLORD", fs::read_to_string(w.directory.path().join("overlord")).unwrap())
            .env("AC_SLOTS", self.root.join("slots"))
            .env("AC_SLOT_COUNT", self.capacity.get())
            .env("AC_REPOSITORIES", self.root.join("repositories.json"))
            .env("AC_WORKER_LOADAVG_FILE", self.root.join("loadavg"))
            .env("HOME", self.root.join("home"))
            .env("CODEX_HOME", self.root.join("codex-home"))
            .env_remove("AC_WORKER_AGENTS")
            .env_remove("AC_CRON_MEMBER")
            .env_remove("AC_CRON_TASKS")
            .env("PATH", format!("{}:{path}", self.root.join("bin").display()));
        command
    }

    pub(crate) fn step(&self, w: &Workspace) -> Value {
        let out = self.tick(w);
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        serde_json::from_slice(&out.stdout).unwrap()
    }

    /// One tick's entry for the worker it followed first.
    pub(crate) fn follow(&self, w: &Workspace) -> Value {
        self.step(w)["workers"][0].clone()
    }

    pub(crate) fn slot(&self) -> PathBuf {
        self.root.join("slots/1")
    }

    pub(crate) fn shell(&self) -> Value {
        let slot = self.slot();
        pane("%5", "shell", "", "running", json!({"pid":77,"started":5,"cwd":slot}))
    }
}

/// One authenticated GET as the peer sends it, without decoding; ENCODING asks for compression.
pub(crate) fn get(w: &Workspace, key: &str, route: &str, encoding: &str) -> (u16, Vec<u8>) {
    let mut request = w.http.get(format!("{}/api/{route}", w.endpoint)).header("authorization", format!("Bearer {}", key.trim()));
    if !encoding.is_empty() {
        request = request.header("accept-encoding", encoding);
    }
    let mut response = request.call().unwrap();
    let status = response.status().as_u16();
    (status, response.body_mut().with_config().limit(64 << 20).read_to_vec().unwrap())
}

/// Check the compact reply against `/state` for this fixture's own session and take.
pub(crate) fn observed(w: &Workspace, name: &str, task: &str) -> Value {
    let key = fs::read_to_string(w.credential(name)).unwrap();
    let (status, small) = get(w, &key, &format!("worker-facts?task={task}"), "");
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&small));
    let (_, whole) = get(w, &key, "state", "");
    let (facts, view): (Value, Value) = (serde_json::from_slice(&small).unwrap(), serde_json::from_slice(&whole).unwrap());
    let find = |list: &Value, field: &str, id: &Value| list.as_array().unwrap().iter().find(|i| i[field] == *id).cloned();
    let me = json!(name);
    let entry = find(&view["journal"]["tasks"], "id", &json!(task));
    let did = |list: &str, field: &str| entry.as_ref().is_some_and(|t| find(&t[list], field, &me).is_some());
    let grant = find(&view["grants"], "id", &json!(format!("{name}-grant")));
    let session = find(&view["sessions"], "id", &me).unwrap();
    let assigned = view["threads"].as_array().unwrap().iter().any(|t| t["session"] == me && t["target"] == json!({"kind":"task","id":task}));
    let live_grant = grant.as_ref().is_some_and(|g| {
        g["revoked_at"].is_null()
            && g["issuer"] == "administration"
            && g["scope"] == json!({"kind":"target","key":format!("task:{task}")})
            && g["capabilities"] == json!(["work"])
    });
    let mut expected = json!({
        "grant": grant.is_some(),
        "taken": did("sorties", "owner"),
        "reported": did("reports", "actor"),
        "assigned": assigned,
        "routed": live_grant && assigned,
        "phase": entry.as_ref().map(|t| t["state"]["phase"].clone()).unwrap_or(Value::Null),
        "provider_session": session["provider_session"],
    });
    if let Some(t) = entry.filter(|t| t["state"]["phase"] == "running")
        && let Some(take) = find(&t["sorties"], "id", &t["current_sortie"])
        && take["owner"] == me
    {
        expected["engine"] = session["engine"].clone();
        expected["sortie"] = take;
        // These Codex takes have had no native observation yet.
        expected["idle"] = json!({"finished":0,"stage":null});
    }
    assert_eq!(facts, expected, "the compact reply must describe only this worker");
    facts
}
