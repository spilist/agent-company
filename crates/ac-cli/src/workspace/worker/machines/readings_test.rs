use super::*;
use serde_json::json;
use std::fs;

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
    let said: Vec<String> = shown.iter().map(|m| m.activity()).collect();
    let line = |host: &str| said.iter().find(|l| l.starts_with(host)).unwrap();
    assert!(
        line("mac").contains("Claude assignment unknown"),
        "{said:?}"
    );
    assert_eq!(line("mac").matches("assignment unknown").count(), 1);
    for host in ["here", "unread"] {
        assert!(!line(host).contains("assignment unknown"), "{said:?}");
    }
    fs::remove_file(root.join("worker-runs.json")).unwrap();
    let shown = machines(root, &journal, &sessions);
    let said: Vec<String> = shown.iter().map(|m| m.activity()).collect();
    assert!(!said.concat().contains("assignment unknown"), "{said:?}");
}
