use super::super::duty::until;
use super::super::{Workspace, json};

/// Makes the first retro due at any wall clock and waits for it; returns its conversation.
pub(super) fn first_retro(w: &mut Workspace, also: &str) -> String {
    w.apply(
        "retro-early",
        "commander",
        json!({"operation":"retro","hour":0,"minute":0,"period_hours":24,"reason":"Make the first retro due at any wall clock"}),
    );
    w.stop();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch(&format!(
        "UPDATE workspace_settings SET value=CAST(strftime('%s','now','-2 days') AS INTEGER) WHERE key='retro_install_unix'; {also}"
    ))
    .unwrap();
    drop(db);
    w.start();
    until("the first retro appears", 90, || {
        !w.show()["retro"]["latest"].is_null()
    });
    let thread = &w.show()["retro"]["latest"]["thread"];
    thread.as_str().unwrap().to_owned()
}

/// A workspace with a goal and its first retro.
pub(super) fn setup() -> (Workspace, String) {
    let mut w = Workspace::new();
    super::super::conversation::start(&w);
    w.apply(
        "seed",
        "commander",
        json!({"operation":"open","title":"seed","body":"Review a change","requirements":"Check publication","session":"worker-a","consumer":"commander"}),
    );
    let thread = first_retro(&mut w, "");
    (w, thread)
}

pub(super) fn mission(w: &Workspace) -> String {
    w.show()["journal"]["missions"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

pub(super) fn link(w: &Workspace, thread: &str, mission: &str, key: &str, title: &str) -> String {
    w.apply(key,"commander",json!({"operation":"work","thread":thread,"basis":super::super::delegation::basis(w,thread),"mission":mission,"mission_revision":1,"title":title,"requirements":"Compare the next run","consumer":"commander","session":"worker-a"}))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned()
}

pub(super) fn accept(w: &Workspace, task: &str, key: &str) {
    let taken = w.apply(
        &format!("{key}-take"),
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis_for(task)}),
    );
    let sortie = taken["result"]["key"].as_str().unwrap().to_owned();
    w.apply(
        &format!("{key}-result"),
        "worker-a",
        json!({"operation":"report","task":task,"expected":w.basis_for(task),"sortie":sortie,"summary":"Measured","evidence":[{"reference":"run","observation":"Timing recorded"}]}),
    );
    w.apply(
        &format!("{key}-accept"),
        "commander",
        json!({"operation":"assess","task":task,"expected":w.basis_for(task),"report":format!("ws-{key}-result"),"verdict":"accept","summary":"Baseline recorded","evidence":[{"reference":"run","observation":"Counterexample: missing baseline.\nRuled out by both timings."}]}),
    );
}

pub(super) fn row<'a>(body: &'a str, task: &str) -> &'a str {
    body.lines()
        .find(|line| line.starts_with(&format!("- {task} · ")))
        .unwrap_or_else(|| panic!("missing row for {task}: {body}"))
}

pub(super) fn retro_body(view: &serde_json::Value) -> &str {
    let thread = &view["retro"]["latest"]["thread"];
    view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["thread"] == *thread && c["id"].as_str().unwrap().ends_with("-body"))
        .unwrap()["body"]
        .as_str()
        .unwrap()
}

/// Reports the daily mutation run's test review as its observe request does.
pub(super) fn review(w: &Workspace, key: &str, valid: u64, summary: &str) {
    w.apply(
        key,
        "worker-a",
        json!({"operation":"observe","valid_seconds":valid,"readings":[
        {"subject":"mutation test review","level":"attention","summary":summary},
        {"subject":"Overlord exchange","level":"unknown","summary":"upstream unavailable"}]}),
    );
}

pub(super) fn standing_of(w: &Workspace, task: &str) -> String {
    w.show()["goals"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["work"].as_array().unwrap())
        .find(|work| work["task"] == json!(task))
        .map(|work| work["standing"].as_str().unwrap().to_owned())
        .unwrap()
}

pub(super) fn follow_up(body: &str) -> &str {
    body.split_once("열린 목표").unwrap().0
}

pub(super) fn listed(w: &Workspace) -> Vec<String> {
    follow_up(retro_body(&w.show()))
        .lines()
        .filter_map(|line| line.strip_prefix("- ")?.split_once(" · "))
        .filter(|(id, _)| id.starts_with("ws-"))
        .map(|(id, _)| id.to_owned())
        .collect()
}

pub(super) fn next_retro(w: &mut Workspace) -> String {
    let first = w.show()["retro"]["latest"]["id"].clone();
    w.stop();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    // Retro IDs have second precision. Advance past the previous ID before restarting.
    until("the previous ID expires", 5, || {
        db.query_row(
            "SELECT strftime('%s','now') > strftime('%s',max(window_end)) FROM workspace_retros",
            [],
            |row| row.get(0),
        )
        .unwrap()
    });
    db.execute(
        "UPDATE workspace_retros SET window_end = datetime(window_end, '-26 hours')",
        [],
    )
    .unwrap();
    drop(db);
    w.start();
    until("the retro appears", 90, || {
        w.show()["retro"]["latest"]["id"] != first
    });
    retro_body(&w.show()).to_owned()
}
