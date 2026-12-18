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
    let stand = Overlord::start(&w, [persons.clone(), vec![own.clone()]].concat());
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

    // A worker's key reads nothing, as for the terminal list.
    let refused = reach(&w, "automat", None);
    assert!(!refused.status.success(), "{refused:?}");

    // The peer does not answer: that is its error, not an empty machine. Nothing is typed.
    let reading = success(reach(&w, "commander", None));
    assert_eq!(reading["roster"], json!(["fixture", "build"]));
    let build = &reading["hosts"][1];
    assert_eq!((&build["name"], &build["reached"], &build["panes"]), (&json!("build"), &json!(false), &Value::Null));
    assert!(build["error"].is_string(), "{build}");
    assert!(build["settings"].is_null(), "no survey of the peer is a missing reading: {build}");
    let mine = row(&reading, "fixture", "%1");
    assert_eq!((&mine["sessions"], &mine["input"], &mine["receiver"]), (&json!(["worker-a"]), &json!(true), &json!("ready")));
    let stranger = row(&reading, "fixture", "%7");
    assert_eq!((&stranger["sessions"], &stranger["input"]), (&json!([]), &json!(false)));
    assert!(stranger["missing"][0].as_str().unwrap().contains("thread-b"), "{stranger}");
    let vague = row(&reading, "fixture", "%9")["missing"].to_string();
    assert!(vague.contains("no session ID") && vague.contains("even after registration"), "{vague}");
    let shell = row(&reading, "fixture", "%4");
    assert!(shell["input"] == false && shell["missing"].is_null(), "{shell}");
    // The setting is read per machine with its check time; an entry naming no machine shows.
    let clis = &reading["hosts"][0]["settings"]["clis"];
    let skipped = |name: &str| clis.as_array().unwrap().iter().find(|c| c["name"] == name).unwrap()["skipped"].clone();
    assert_eq!((skipped("codex"), skipped("claude")), (json!(true), json!(false)));
    assert!(reading["hosts"][0]["settings"]["checked_at"].is_u64());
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
    assert!(row(&reading, "build", "%3")["missing"].to_string().contains("No current seat reading"));
    let only = success(reach(&w, "commander", Some("build")));
    assert_eq!(only["hosts"].as_array().unwrap().len(), 1);

    // An unread roster is said so and fails; it is never one machine without peers.
    stand.set_peers(vec![json!("broken")]);
    let unread = reach(&w, "commander", None);
    assert!(!unread.status.success());
    assert!(String::from_utf8_lossy(&unread.stderr).contains("roster was not read"), "{unread:?}");
    assert!(stand.posts(200).is_empty() && remote.posts(200).is_empty());
}
