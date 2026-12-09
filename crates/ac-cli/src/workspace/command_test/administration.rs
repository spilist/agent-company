use super::{Workspace, success};
use serde_json::{Value, json};
use std::{fs, process::Command};

fn administer(w: &Workspace, key: &str, acting: [&str; 2], command: Value) -> std::process::Output {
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
    let mut spoken = w.command("spoken", "worker-a", comment);
    let path = w.directory.path().join("spoken.json");
    let mut named: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    named["acting"] = json!("worker-b");
    fs::write(&path, named.to_string()).unwrap();
    let code = spoken.output().unwrap().status.code();
    assert_eq!(code, Some(2), "only the key names another");

    let command = |name: &str| {
        let thread = w.show()["threads"][0].clone();
        let expected = thread["basis"]["task"]["expected"].clone();
        match name {
            "comment" => json!({"operation":"comment","thread":TASK,"body":"Words"}),
            "discuss" => {
                json!({"operation":"discuss","target":{"kind":"task","id":TASK},"body":"Words","session":null})
            }
            "hold" => json!({"operation":"hold","thread":TASK,"seconds":60,"reason":"Fixture"}),
            "take" => json!({"operation":"take","task":TASK,"expected":expected}),
            "assign" => {
                json!({"operation":"assign","thread":TASK,"generation":thread["generation"],"expected":expected,"session":"worker-b","reason":"Fixture"})
            }
            "revise" => {
                json!({"operation":"revise","task":TASK,"expected":expected,"title":"Revised","requirements":"Revised.","consumer":"commander","reason":"Fixture"})
            }
            "bind" => {
                json!({"operation":"bind","commission":"post","generation":0,"session":"administration","reason":"Fixture","evidence":[{"reference":"fixture","observation":"Seen."}]})
            }
            "cancel" => {
                json!({"operation":"cancel","task":TASK,"expected":expected,"reason":"Fixture"})
            }
            _ => {
                json!({"operation":"open","title":"Second","body":"Words","requirements":"Any.","session":null,"consumer":"commander"})
            }
        }
    };
    let refused = [
        "comment", "discuss", "hold", "take", "assign", "revise", "cancel", "open", "bind",
    ];
    for name in refused {
        let kept = || {
            let (view, journal) = (w.show(), ["tasks", "missions", "entries"]);
            let journal = journal.map(|field| view["journal"][field].clone());
            json!([journal, view["comments"], view["threads"]])
        };
        let before = kept();
        let key = format!("administration-{name}");
        let output = administer(&w, &key, A, command(name));
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.code() == Some(2) && said.contains("lacks authority"),
            "{name}: {said}"
        );
        assert_eq!(before, kept(), "{name}");
    }
    for name in refused {
        let actor = if name == "take" {
            "worker-a"
        } else {
            "commander"
        };
        w.apply(&format!("own-{name}"), actor, command(name));
    }
}
