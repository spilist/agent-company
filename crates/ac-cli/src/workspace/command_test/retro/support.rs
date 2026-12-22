use super::super::duty::until;
use super::super::{Workspace, json};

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
