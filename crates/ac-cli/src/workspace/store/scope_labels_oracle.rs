//! How a board found the titles it leaves out while it still held every row.
use serde_json::Value;

pub(in crate::workspace) fn labels(value: &Value) -> Value {
    use std::collections::{BTreeMap, BTreeSet};
    let rows = |rows: &'_ Value| rows.as_array().cloned().unwrap_or_default();
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let mut boards = BTreeMap::new();
    for board in rows(&value["boards"]["list"]) {
        for id in rows(&board["threads"]) {
            boards
                .entry(text(&id))
                .or_insert_with(|| board["key"].clone());
        }
    }
    let frames: BTreeMap<String, Value> = rows(&value["frames"])
        .iter()
        .map(|frame| (text(&frame["id"]), frame["title"].clone()))
        .collect();
    let mut opening: BTreeMap<String, String> = BTreeMap::new();
    for comment in value["comments"].as_array().into_iter().flatten() {
        if comment["landing_review"].as_bool() != Some(true) {
            opening.entry(text(&comment["thread"])).or_insert_with(|| {
                let words: Vec<&str> = comment["body"]
                    .as_str()
                    .unwrap_or_default()
                    .split_whitespace()
                    .collect();
                words.join(" ").chars().take(95).collect()
            });
        }
    }
    let mut open = BTreeSet::new();
    let mut threads = Vec::new();
    for thread in value["threads"].as_array().into_iter().flatten() {
        let id = text(&thread["id"]);
        let frame = frames.get(&text(&thread["interpretation"]["frame"]));
        let task = &thread["target"]["id"];
        if frame.is_none() && thread["target"]["kind"] == "task" && *task == thread["id"] {
            open.insert(id);
            continue;
        }
        let title = frame
            .cloned()
            .unwrap_or_else(|| Value::String(opening.get(&id).cloned().unwrap_or_default()));
        let mut row = serde_json::json!({"id": id, "title": title});
        if let Some(board) = boards.get(&id) {
            row["board"] = board.clone();
        }
        if thread["target"]["kind"] == "task" {
            row["task"] = task.clone();
        }
        threads.push(row);
    }
    let tasks: Vec<Value> = value["journal"]["tasks"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|task| {
            let id = text(&task["id"]);
            let title = task["revisions"].as_array().and_then(|rows| rows.last());
            let mut row = serde_json::json!({"id": id, "mission": task["mission"], "title": title.map(|last| last["title"].clone())});
            if open.contains(&id) {
                row["open"] = Value::Bool(true);
            }
            row
        })
        .collect();
    serde_json::json!({"threads": threads, "tasks": tasks})
}
