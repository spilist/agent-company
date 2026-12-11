use super::{Workspace, json};

#[cfg(unix)]
#[test]
fn provider_registration_is_visible_after_restart_without_enabling_delivery() {
    let mut w = Workspace::new();
    let old = w.show()["sessions"].clone();
    for (id, kind) in [
        ("muse-one", "muse"),
        ("open-one", "opencode"),
        ("future-one", "future-cli2"),
    ] {
        let command = json!({"operation":"register","session":id,"engine":kind,"provider_session":format!("native-{id}"),"label":id});
        let first = w.apply(id, "commander", command.clone());
        assert_eq!(first, w.apply(id, "commander", command));
        assert!(!w.command(id,"commander",json!({"operation":"register","session":id,"engine":"changed","provider_session":"changed","label":id})).output().unwrap().status.success());
    }
    for (i, kind) in ["", "A", "a-", "a--b", "a/b", "한"].iter().enumerate() {
        assert!(!w.command(&format!("bad-{i}"),"commander",json!({"operation":"register","session":format!("bad-{i}"),"engine":kind,"provider_session":"p","label":"bad"})).output().unwrap().status.success());
    }
    assert!(!w.command("no-authority","worker-a",json!({"operation":"register","session":"evil","engine":"muse","provider_session":"p","label":"bad"})).output().unwrap().status.success());
    w.stop();
    w.start();
    let sessions = w.show()["sessions"].as_array().unwrap().clone();
    for row in old.as_array().unwrap() {
        assert!(sessions.contains(row));
    }
    for kind in ["muse", "opencode", "future-cli2"] {
        assert!(sessions.iter().any(|s| s["engine"] == kind));
    }
}
