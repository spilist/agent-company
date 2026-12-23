use super::Workspace;
use serde_json::{Value, json};
use std::process::Command;

fn expected(w: &Workspace, task: &str) -> Value {
    let view = w.show();
    let thread = view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["target"] == json!({"kind":"task","id":task}))
        .unwrap();
    thread["basis"]["task"]["expected"].clone()
}
pub(super) fn take(w: &Workspace, key: &str, actor: &str, task: &str) -> Value {
    w.apply(
        key,
        actor,
        json!({"operation":"take","task":task,"expected":expected(w, task)}),
    )
}
pub(super) fn report(w: &Workspace, key: &str, actor: &str, task: &str, sortie: &str) -> Value {
    w.apply(
        key,
        actor,
        json!({"operation":"report","task":task,"expected":expected(w, task),
            "sortie":sortie,"summary":"The condition was handled.",
            "evidence":[{"reference":"fixture","observation":"The work was delivered."}]}),
    )
}
pub(super) fn accept(
    w: &Workspace,
    key: &str,
    actor: &str,
    task: &str,
    counterexample: &str,
) -> Value {
    let view = w.show();
    let row = view["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task)
        .unwrap();
    let report = row["latest_report"].as_str().unwrap();
    w.apply(
        key,
        actor,
        json!({"operation":"assess","task":task,"expected":expected(w, task),
            "report":report,"verdict":"accept","summary":"The result is checked.",
            "evidence":[{"reference":"fixture","observation":format!("Counterexample: {counterexample}\nRuled out by the fixture path.")}]}),
    )
}
pub(super) fn grant(w: &Workspace, key: &str, actor: &str, scope: Value, capability: &str) {
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        key,
        "commander",
        json!({"operation":"grant","session":actor,"scope":scope,"capabilities":[capability],
            "source":source,"reason":"Fixture bounded authority"}),
    );
}
pub(super) fn register(w: &Workspace, actor: &str) {
    w.apply(
        &format!("register-{actor}"),
        "commander",
        json!({"operation":"register","session":actor,"engine":"claude","provider_session":format!("fixture-{actor}"),"label":actor}),
    );
    let keyed = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "key", w.store.to_str().unwrap(), actor])
        .output()
        .unwrap();
    assert!(keyed.status.success());
}
pub(super) fn look(w: &Workspace) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "look", &w.endpoint])
        .arg(w.credential("commander"))
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()
}

#[path = "next_wake.rs"]
mod next_wake;
