use super::*;
use crate::success;

fn reach(w: &Workspace, actor: &str, host: Option<&str>) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command.args(["workspace", "reach", &w.endpoint]).arg(w.credential(actor));
    command.args(host).output().unwrap()
}

fn row<'a>(reading: &'a Value, host: &str, pane: &str) -> &'a Value {
    let host = reading["hosts"].as_array().unwrap().iter().find(|h| h["name"] == host).unwrap();
    host["panes"].as_array().unwrap().iter().find(|p| p["pane"] == pane).unwrap()
}

#[test]
fn one_reading_tells_an_unread_machine_from_an_empty_one_and_a_registered_pane_from_a_persons() {
    let own = pane("%1", "codex", OWN, "idle", json!({}));
    let persons = vec![
        pane("%7", "codex", "thread-b", "idle", json!({})),
        pane("%9", "codex", "", "idle", json!({"session_id":null,"state_approx":true})),
        pane("%4", "shell", "", "idle", json!({"session_id":null})),
    ];
    let mut w = Workspace::empty();
    // A registered session whose pane Overlord only guesses at: known to ac, yet never typed into.
    let guessed = pane("%2", "codex", "thread-automat", "idle", json!({"state_approx":true}));
    let stand = Overlord::start(&w, [persons.clone(), vec![own.clone(), guessed]].concat());
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    std::fs::create_dir_all(&w.store).unwrap();
    std::fs::write(w.store.join("worker-local.json"), json!([{"host":"fixture","checked_at":now,"agents":{}},[]]).to_string()).unwrap();
    w.start();
    for id in ["worker-a", "automat"] {
        w.apply(id,"commander",json!({"operation":"register","session":id,"engine":"codex","provider_session":format!("thread-{id}"),"label":id}));
    }
    let mut key = Command::new(env!("CARGO_BIN_EXE_ac"));
    assert!(key.args(["workspace", "key"]).arg(&w.store).arg("automat").output().unwrap().status.success());
    let (listener, remote_base, remote) = Overlord::unreachable(vec![]);
    stand.set_peers(vec![json!({"name":"build","url":remote_base})]);
    w.apply("skip","commander",json!({"operation":"seat_loop","enabled":false,"skip":["codex@fixture","claude@nowhere"],"reason":"Fixture","expected":0}));

    // A worker's key reads nothing, as for the terminal list; the current main's reads it all.
    let refused = reach(&w, "automat", None);
    assert!(!refused.status.success(), "{refused:?}");
    w.apply("request","commander",json!({"operation":"open","title":"Reach","body":"Look.","requirements":"Seen.","consumer":"commander","session":null}));
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("commission","commander",json!({"operation":"commission","role":"main","sessions":["automat"],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"Fixture main"}));
    w.apply("bind","automat",json!({"operation":"bind","commission":"commission","generation":0,"session":"automat","reason":"Fixture main","evidence":[{"reference":"fixture","observation":"Main is registered"}]}));
    assert_eq!(success(reach(&w, "automat", None))["roster"], json!(["fixture", "build"]));

    // The peer does not answer: that is its error, not an empty machine. Nothing is typed.
    let reading = success(reach(&w, "commander", None));
    assert_eq!(reading["roster"], json!(["fixture", "build"]));
    let build = &reading["hosts"][1];
    assert_eq!((&build["name"], &build["reached"], &build["panes"]), (&json!("build"), &json!(false), &Value::Null));
    assert!(build["error"].is_string(), "{build}");
    assert!(build["settings"]["checked_at"].is_null(), "no survey of the peer is a missing reading: {build}");
    let mine = row(&reading, "fixture", "%1");
    assert_eq!((&mine["sessions"], &mine["input"], &mine["receiver"]), (&json!(["worker-a"]), &json!(true), &json!("ready")));
    assert!(mine["problem"].is_null(), "a pane ac types into has no problem: {mine}");
    let vague = row(&reading, "fixture", "%2");
    assert_eq!((&vague["sessions"], &vague["input"], &vague["receiver"]), (&json!(["automat"]), &json!(false), &json!("approximate")));
    assert!(vague["problem"].as_str().unwrap().contains("without reopening"), "{vague}");
    let stranger = row(&reading, "fixture", "%7");
    assert_eq!((&stranger["sessions"], &stranger["input"]), (&json!([]), &json!(false)));
    assert!(stranger["missing"][0].as_str().unwrap().contains("thread-b"), "{stranger}");
    let vague = row(&reading, "fixture", "%9")["missing"].to_string();
    assert!(vague.contains("no session ID") && vague.contains("registered or not"), "{vague}");
    let shell = row(&reading, "fixture", "%4");
    assert!(shell["input"] == false && shell["missing"].is_null(), "{shell}");
    // The setting is read per machine with its check time; an entry naming no machine shows.
    let clis = &reading["hosts"][0]["settings"]["clis"];
    let skipped = |name: &str| clis.as_array().unwrap().iter().find(|c| c["name"] == name).unwrap()["skipped"].clone();
    assert_eq!((skipped("codex"), skipped("claude")), (json!(true), json!(false)));
    assert!(reading["hosts"][0]["settings"]["checked_at"].is_u64());
    assert!(reading["hosts"][0]["settings"]["peer_request"].is_null(), "this machine asks itself nothing");
    let shown = w.show()["seat"]["machines"][0]["agents"].clone();
    let cell = |name: &str| shown.as_array().unwrap().iter().find(|a| a["name"] == name).unwrap()["skipped"].clone();
    assert_eq!((cell("codex"), cell("claude")), (json!(true), json!(false)), "the board skips it here only");
    assert_eq!(w.show()["seat"]["unknown_skip"], json!(["claude@nowhere"]));
    assert!(stand.posts(200).is_empty());

    // A machine the roster does not name is a failure that lists the names.
    let absent = reach(&w, "commander", Some("absent"));
    assert!(!absent.status.success());
    assert!(String::from_utf8_lossy(&absent.stderr).contains("roster names: fixture, build"), "{absent:?}");

    // The same session on two machines: neither pane receives input, as delivery decides.
    remote.set(vec![own.clone(), pane("%3", "claude", "thread-c", "working", json!({}))]);
    Overlord::run(listener, remote.clone());
    let reading = success(reach(&w, "commander", None));
    for host in ["fixture", "build"] {
        let held = row(&reading, host, "%1");
        assert_eq!((&held["input"], &held["receiver"]), (&json!(false), &json!("ambiguous")), "{host}");
    }
    assert!(row(&reading, "build", "%3")["missing"].to_string().contains("No current CLI settings"));
    let only = success(reach(&w, "commander", Some("build")));
    assert_eq!(only["hosts"].as_array().unwrap().len(), 1);
    assert!(row(&reading, "build", "%1")["problem"].as_str().unwrap().contains("ambiguous"));
    // A busy registered pane is still where its messages go; delivery waits for it.
    remote.set(vec![pane("%1", "codex", OWN, "working", json!({}))]);
    stand.set(persons.clone());
    let busy = success(reach(&w, "commander", Some("build")));
    let held = row(&busy, "build", "%1");
    assert_eq!((&held["input"], &held["receiver"], &held["problem"]), (&json!(true), &json!("busy"), &Value::Null));

    // An unread roster is said so and fails; it is never one machine without peers.
    stand.set_peers(vec![json!("broken")]);
    let unread = reach(&w, "commander", None);
    assert!(!unread.status.success());
    assert!(String::from_utf8_lossy(&unread.stderr).contains("roster was not read"), "{unread:?}");
    assert!(stand.posts(200).is_empty() && remote.posts(200).is_empty());
}

#[path="delivery_pending.rs"] mod delivery_pending;
