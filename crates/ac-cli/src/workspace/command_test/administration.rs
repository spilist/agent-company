use super::{Workspace, success};
use serde_json::{Value, json};
use std::{fs, process::Command};

fn administer(w: &Workspace, key: &str, acting: Value, command: Value) -> std::process::Output {
    let path = w.directory.path().join(format!("{key}.json"));
    let request = json!({"key":key,"acting":acting,"command":command});
    fs::write(&path, request.to_string()).unwrap();
    let mut apply = Command::new(env!("CARGO_BIN_EXE_ac"));
    apply.args(["workspace", "apply", &w.endpoint]);
    apply.arg(w.credential("administration")).arg(path);
    apply.output().unwrap()
}

#[test]
fn the_administration_key_registers_grants_and_revokes_for_a_named_session_and_nothing_else() {
    const TASK: &str = "ws-request-task";
    let w = Workspace::new();
    w.open();
    let source = w.show()["comments"][0]["source"].clone();
    let register = |id: &str| json!({"operation":"register","session":id,"engine":"codex","provider_session":id,"label":id});
    let grant = json!({"operation":"grant","session":"worker-c","scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Fixture"});
    let receipt = success(administer(&w, "c", json!("worker-a"), register("worker-c")));
    assert_eq!(receipt["actor"], "administration");
    assert_eq!(receipt["acting"], "worker-a");
    success(administer(&w, "c-grant", json!("worker-a"), grant.clone()));
    let granted = w.show()["grants"][0].clone();
    assert_eq!(granted["issuer"], "administration");
    assert_eq!(granted["acting"], "worker-a");
    let revoke = json!({"operation":"revoke","grant":"c-grant","reason":"Fixture"});
    success(administer(&w, "c-revoke", Value::Null, revoke));
    for (key, acting, command) in [
        ("nobody", json!("nobody"), grant.clone()),
        ("reserved", Value::Null, register("administration")),
    ] {
        assert_eq!(administer(&w, key, acting, command).status.code(), Some(2));
    }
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
            "cancel" => {
                json!({"operation":"cancel","task":TASK,"expected":expected,"reason":"Fixture"})
            }
            _ => {
                json!({"operation":"open","title":"Second","body":"Words","requirements":"Any.","session":null,"consumer":"commander"})
            }
        }
    };
    let refused = [
        "comment", "discuss", "hold", "take", "assign", "revise", "cancel", "open",
    ];
    for name in refused {
        w.reject(
            &format!("administration-{name}"),
            "administration",
            command(name),
        );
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
