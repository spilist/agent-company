use super::{Workspace, success};
use serde_json::{Value, json};
use std::{fs, process::Command};

pub(crate) fn administer(
    w: &Workspace,
    key: &str,
    acting: [&str; 2],
    command: Value,
) -> std::process::Output {
    let [acting, proof] = acting;
    let path = w.directory.path().join(format!("{key}.json"));
    let mut request = json!({"key":key,"command":command});
    if !acting.is_empty() {
        request["acting"] = json!(acting);
    }
    fs::write(&path, request.to_string()).unwrap();
    let mut apply = Command::new(env!("CARGO_BIN_EXE_ac"));
    apply.args(["workspace", "apply", &w.endpoint]);
    apply.arg(w.credential("administration")).arg(path);
    if !proof.is_empty() {
        apply.arg(w.credential(proof));
    }
    apply.output().unwrap()
}

const A: [&str; 2] = ["worker-a", "worker-a"];

#[test]
fn the_administration_key_registers_grants_and_revokes_for_a_named_session_and_nothing_else() {
    const TASK: &str = "ws-request-task";
    let w = Workspace::new();
    w.open();
    let source = w.show()["comments"][0]["source"].clone();
    let register = |id: &str| json!({"operation":"register","session":id,"engine":"codex","provider_session":id,"label":id});
    let grant = json!({"operation":"grant","session":"worker-c","scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Fixture"});
    let receipt = success(administer(&w, "c", A, register("worker-c")));
    assert_eq!(receipt["actor"], "administration");
    assert_eq!(receipt["acting"], "worker-a");
    success(administer(&w, "c-grant", A, grant.clone()));
    let granted = w.show()["grants"][0].clone();
    assert_eq!(granted["issuer"], "administration");
    assert_eq!(granted["acting"], "worker-a");
    let revoke = json!({"operation":"revoke","grant":"c-grant","reason":"Fixture"});
    success(administer(&w, "c-revoke", A, revoke));
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.busy_timeout(std::time::Duration::from_secs(30)).unwrap();
    let stored = "INSERT INTO workspace_sessions(id,document) VALUES ('administration',?1)";
    db.execute(stored, [json!({"id":"administration","engine":"codex","provider_session":"older","label":"older","registered_at":"2026-01-01T00:00:00Z"}).to_string()]).unwrap();
    let every = ["create", "work", "manage", "assess", "publish"];
    let held = json!({"operation":"grant","session":"administration","scope":{"kind":"company"},"capabilities":every,"source":source,"reason":"An older store"});
    w.apply("older-grant", "commander", held);
    w.apply("post", "commander", json!({"operation":"commission","role":"main","sessions":["administration"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"An older store"}));
    for (key, acting, command) in [
        ("nobody", ["nobody", ""], grant.clone()),
        ("unnamed", ["", ""], grant.clone()),
        ("unnamed-proof", ["", "worker-a"], grant.clone()),
        ("unproved", ["worker-a", ""], grant.clone()),
        ("another", ["worker-a", "worker-b"], grant.clone()),
        ("person", ["commander", "commander"], grant.clone()),
        (
            "itself",
            ["administration", "administration"],
            grant.clone(),
        ),
        ("reserved", A, register("administration")),
        ("reserved-again", A, register("controller")),
    ] {
        let refused = administer(&w, key, acting, command);
        assert_eq!(refused.status.code(), Some(2), "{key}");
    }
    assert_eq!(w.show()["grants"].as_array().unwrap().len(), 4);
    let comment = json!({"operation":"comment","thread":TASK,"body":"Mine"});
    let mut spoken = w.command("spoken", "worker-a", comment.clone());
    let path = w.directory.path().join("spoken.json");
    let mut named: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    named["acting"] = json!("worker-b");
    fs::write(&path, named.to_string()).unwrap();
    let code = spoken.output().unwrap().status.code();
    assert_eq!(code, Some(2), "only the key names another");

    // Exercise each distinct guard here. Lean proves same_authority_for_creation_and_management.
    let kept = || {
        let view = w.show();
        let journal = ["tasks", "missions", "entries"].map(|field| &view["journal"][field]);
        let workspace = ["comments", "threads", "commissions"].map(|field| &view[field]);
        json!([journal, workspace])
    };
    let check = |actor: &str, command: Value| {
        let name = command["operation"].as_str().unwrap();
        let before = kept();
        let output = administer(&w, &format!("administration-{name}"), A, command.clone());
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.code() == Some(2) && said.contains("lacks authority"),
            "{name}: {said}"
        );
        assert_eq!(before, kept(), "{name}");
        w.apply(&format!("own-{name}"), actor, command);
    };
    check("commander", comment);
    check(
        "worker-a",
        json!({"operation":"take","task":TASK,"expected":w.basis_for(TASK)}),
    );
    let thread = &w.show()["threads"][0];
    check(
        "commander",
        json!({"operation":"assign","thread":TASK,"generation":thread["generation"],"expected":thread["basis"]["task"]["expected"],"session":"worker-b","reason":"Fixture"}),
    );
    check(
        "commander",
        json!({"operation":"open","title":"Second","body":"Words","requirements":"Any.","session":null,"consumer":"commander"}),
    );
    check(
        "commander",
        json!({"operation":"bind","commission":"post","generation":0,"session":"administration","reason":"Fixture","evidence":[{"reference":"fixture","observation":"Seen."}]}),
    );
}

#[cfg(unix)]
#[test]
fn provider_registration_is_visible_after_restart_without_enabling_delivery() {
    let mut w = Workspace::new();
    let old = w.show()["sessions"].clone();
    let providers = ["future-cli2", "muse", "opencode", "a", "aa", "a-0"];
    for (i, kind) in providers.iter().enumerate() {
        let id = &format!("provider-{i}");
        let mut command = json!({"operation":"register","session":id,"engine":kind,"provider_session":format!("native-{id}"),"label":id});
        let first = w.apply(id, "commander", command.clone());
        if i == 0 {
            assert_eq!(first, w.apply(id, "commander", command.clone()));
            command["engine"] = json!("changed");
            let out = w.command(id, "commander", command).output().unwrap();
            assert_eq!(out.status.code(), Some(2));
            assert!(
                String::from_utf8_lossy(&out.stderr).contains("already identifies different input")
            );
        }
    }
    let invalid = ["", "A", "0a", " a", "a-", "a--b", "a/b", "한"];
    for (i, kind) in invalid.iter().enumerate() {
        assert!(!w.command(&format!("bad-{i}"),"commander",json!({"operation":"register","session":format!("bad-{i}"),"engine":kind,"provider_session":"p","label":"bad"})).output().unwrap().status.success());
    }
    assert!(!w.command("no-authority","worker-a",json!({"operation":"register","session":"evil","engine":"muse","provider_session":"p","label":"bad"})).output().unwrap().status.success());
    w.stop();
    w.start();
    let sessions = w.show()["sessions"].as_array().unwrap().clone();
    for row in old.as_array().unwrap() {
        assert!(sessions.contains(row));
    }
    for kind in providers {
        assert!(sessions.iter().any(|s| s["engine"] == kind));
    }
}
