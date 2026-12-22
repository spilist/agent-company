use super::*;
use serde_json::json;
use std::fs;

#[test]
fn imported_peer_survey_is_a_device_without_a_local_survey() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let survey = json!({"host":"peer","checked_at":now(),"agents":{}});
    fs::write(root.join(PEERS), json!({"peer":survey}).to_string()).unwrap();
    let (local, remote) = readings(root);
    assert!(local.is_none());
    assert!(remote["peer"].is_some());
}

#[test]
fn audit_weekly_local_identity_cannot_be_imported_twice() {
    let dir = tempfile::tempdir().unwrap();
    let (root, t) = (dir.path(), now());
    let survey = |host: &str| json!({"host":host,"checked_at":t,"agents":{}});
    fs::write(
        root.join(LOCAL),
        json!([survey("here"), ["there"]]).to_string(),
    )
    .unwrap();
    fs::write(
        root.join(PEERS),
        json!({"here":survey("here"),"there":survey("there")}).to_string(),
    )
    .unwrap();
    let (local, remote) = readings(root);
    assert_eq!(local.unwrap().host, "here");
    assert_eq!(remote.keys().collect::<Vec<_>>(), ["there"]);
}

#[test]
fn audit_weekly_partial_peer_does_not_erase_other_quotas() {
    let dir = tempfile::tempdir().unwrap();
    let (root, t) = (dir.path(), now());
    let survey = |host: &str| json!({"host":host,"checked_at":t,"agents":{"codex":{"profile":"recognized","observer":true,"configured":true,"quota":{"positive":false,"updated_at":t,"reset_at":t+1000}}}});
    fs::write(
        root.join(LOCAL),
        json!([survey("here"), ["there"]]).to_string(),
    )
    .unwrap();
    fs::write(
        root.join(PEERS),
        json!({"bad":{"host":"bad"},"there":survey("there")}).to_string(),
    )
    .unwrap();
    let rows = limits::hosts(root, t - 1000, t);
    let row = |name: &str| rows.iter().find(|r| r["host"] == name).unwrap();
    assert_eq!(row("there")["limits"][0]["state"], "at_limit");
    assert!(row("bad")["checked_at"].is_null());
    assert!(readings(root).1["there"].is_some());
}

#[test]
fn audit_weekly_old_survey_cannot_certify_fresh_quota() {
    let dir = tempfile::tempdir().unwrap();
    let (root, t) = (dir.path(), now());
    let survey = json!({"host":"here","checked_at":t-1200001,"agents":{"codex":{"profile":"recognized","observer":true,"configured":true,"quota":{"positive":true,"updated_at":t-1199999,"reset_at":t+3600000}}}});
    fs::write(root.join(LOCAL), json!([survey, []]).to_string()).unwrap();
    let rows = limits::hosts(root, t - 3600000, t);
    assert_eq!(rows[0]["fresh"], false);
    assert_eq!(rows[0]["limits"][0]["state"], "expired");
}

fn running(owner: &str) -> (crate::journal::Journal, [Session; 1]) {
    let (mut journal, sessions) = super::tests::reports(&[("one", "delivered", owner)]);
    journal.tasks[0].current_sortie = Some("start".into());
    journal.tasks[0].state.phase = crate::journal::generated::Phase::Running;
    (journal, sessions)
}

fn machines(root: &Path, journal: &crate::journal::Journal, sessions: &[Session]) -> Vec<Machine> {
    let status = seat::Status {
        enabled: true,
        seat: Default::default(),
        version: 1,
        reason: None,
        failing: false,
    };
    project(root, journal, sessions, &status)
}

#[test]
fn one_doubtful_run_leaves_the_other_machines_and_clis_idle() {
    let dir = tempfile::tempdir().unwrap();
    let (root, t) = (dir.path(), now());
    let facts = |os: Option<&str>| {
        json!({"observed_at":t,"mobility":"fixed","power":null,"charging":null,
            "intent":"absent","server":null,"os":os})
    };
    let survey =
        |host: &str, os| json!({"host":host,"checked_at":t,"agents":{},"machine":facts(os)});
    fs::write(
        root.join(LOCAL),
        json!([survey("here", Some("linux")), ["mac", "unread"]]).to_string(),
    )
    .unwrap();
    fs::write(
        root.join(PEERS),
        json!({"mac":survey("mac", Some("macos")),"unread":survey("unread", None)}).to_string(),
    )
    .unwrap();
    fs::write(
        root.join("worker-runs.json"),
        r#"[{"host":"mac","agent":"claude","session":"s","task":"one","test":false}]"#,
    )
    .unwrap();
    let (journal, sessions) = running("s");
    let shown = machines(root, &journal, &sessions);
    let said: Vec<String> = shown.iter().map(|m| m.activity(1)).collect();
    let line = |host: &str| said.iter().find(|l| l.starts_with(host)).unwrap();
    assert!(
        line("mac").contains("Claude assignment unknown"),
        "{said:?}"
    );
    assert_eq!(line("mac").matches("assignment unknown").count(), 1);
    for host in ["here", "unread"] {
        assert!(!line(host).contains("assignment unknown"), "{said:?}");
    }
    assert!(line("mac").contains("1 ready need Linux"), "{said:?}");
    assert!(!line("unread").contains("need Linux"), "{said:?}");
    assert!(shown.iter().any(|m| m.names("one")));
    fs::remove_file(root.join("worker-runs.json")).unwrap();
    let shown = machines(root, &journal, &sessions);
    assert!(!shown.iter().any(|m| m.names("one")));
    let said: Vec<String> = shown.iter().map(|m| m.activity(0)).collect();
    assert!(!said.concat().contains("assignment unknown"), "{said:?}");
}

#[test]
fn an_unreadable_start_record_reads_as_unknown_and_a_missing_one_as_no_wait() {
    let dir = tempfile::tempdir().unwrap();
    let (mut journal, _) = running("s");
    journal.tasks[0].current_sortie = None;
    journal.tasks[0].state.phase = crate::journal::generated::Phase::Ready;
    let read = || crate::workspace::worker::holdings::blockers(dir.path(), &journal);
    assert!(read().is_empty());
    let ledger = dir.path().join("worker-resume.sqlite");
    fs::write(
        &ledger,
        "not a database, only text that is long enough to read",
    )
    .unwrap();
    assert_eq!(
        read()["one"],
        "Unknown · the record of start attempts cannot be read"
    );
    fs::remove_file(&ledger).unwrap();
    let db = rusqlite::Connection::open(&ledger).unwrap();
    db.execute_batch("CREATE TABLE seat_state(key TEXT PRIMARY KEY,value TEXT)")
        .unwrap();
    assert!(read().is_empty());
}
