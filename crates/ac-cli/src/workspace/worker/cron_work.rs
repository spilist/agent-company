use super::{Result, client};
use serde_json::{Value, json};
use std::path::Path;

pub(super) fn returnable(board: &Value) -> Vec<(String, u64)> {
    let Some(actor) = board["actor"].as_str() else {
        return Vec::new();
    };
    let tasks = board["journal"]["tasks"].as_array();
    board["threads"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|thread| thread["session"] == actor && thread["target"]["kind"] == "task")
        .filter(|thread| {
            tasks.is_some_and(|tasks| {
                tasks.iter().any(|task| {
                    task["id"] == thread["target"]["id"]
                        && task["state"]["phase"] != "running"
                        && task["state"]["phase"] != "waiting"
                })
            })
        })
        .filter_map(|thread| {
            Some((
                thread["id"].as_str()?.to_owned(),
                thread["generation"].as_u64()?,
            ))
        })
        .collect()
}

pub(super) fn give_back(endpoint: &str, key: &Path, board: &Value) -> Result<(usize, Vec<String>)> {
    let actor = board["actor"].as_str().ok_or("Board has no actor")?;
    let threads = returnable(board);
    let mut refused = Vec::new();
    for (thread, generation) in &threads {
        let command = json!({"operation":"return_thread","thread":thread,"generation":generation,"session":actor});
        let digest = crate::storage::digest(thread.as_bytes());
        let request = json!({"key":format!("{actor}-return-{}-{generation}", &digest[..16]),"acting":null,"command":command});
        if let Err(error) = client::acting_call(endpoint, key, None, "commands", Some(&request)) {
            refused.push(format!("{thread}: {error}"));
        }
    }
    Ok((threads.len() - refused.len(), refused))
}

pub(super) fn open_uncovered(endpoint: &str, key: &Path, board: &Value) -> (Value, Option<Value>) {
    let mission = &board["uncovered"]["mission"];
    match super::next_create::open(endpoint, key, board) {
        Ok(None) => (Value::Null, None),
        Ok(Some(task)) => match client::board_call(endpoint, key) {
            Ok(after) => (json!({"task": task, "mission": mission}), Some(after)),
            Err(error) => (
                json!({"task": task, "mission": mission, "board": error.to_string()}),
                None,
            ),
        },
        Err(error) => (
            json!({"mission": mission, "error": error.to_string()}),
            None,
        ),
    }
}

/// The board carries no messages. A waiting task is stopped only when someone wrote since, so
/// `task_view` reads the conversation of each waiting task this session owns, and of no other.
/// A conversation that cannot be read is named beside the rest and holds back only its own task;
/// after two such reads the controller is not answering, and the rest are named without waiting.
pub(super) fn stopped(
    board: &Value,
    task_view: impl Fn(&str) -> Result<Value>,
) -> (Vec<(String, String)>, Vec<String>) {
    let Some(actor) = board["actor"].as_str() else {
        return Default::default();
    };
    let rows = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let (mut found, mut unread_tasks) = (Vec::new(), Vec::new());
    for task in rows(&board["journal"]["tasks"]) {
        let phase = task["state"]["phase"].as_str();
        let (Some(id), Some(sortie), Some("running" | "waiting")) =
            (task["id"].as_str(), task["current_sortie"].as_str(), phase)
        else {
            continue;
        };
        let owned = rows(&task["sorties"])
            .iter()
            .any(|s| s["id"] == sortie && s["owner"] == actor);
        let threads: Vec<Value> = rows(&board["threads"])
            .into_iter()
            .filter(|t| {
                t["target"]["kind"] == "task" && t["target"]["id"] == id && t["session"] == actor
            })
            .map(|t| t["id"].clone())
            .collect();
        if !owned || threads.is_empty() {
            continue;
        }
        let unread = |c: &Value| {
            threads.contains(&c["thread"])
                && c["actor"] != actor
                && c["acknowledged_by"]
                    .as_array()
                    .is_some_and(|seen| !seen.iter().any(|s| s == actor))
        };
        let resumes = phase == Some("running")
            || match if unread_tasks.len() < 2 {
                task_view(id)
            } else {
                Err("not read after two failed reads".into())
            } {
                Ok(view) => rows(&view["comments"]).iter().any(unread),
                Err(error) => {
                    unread_tasks.push(format!("{id}: {error}"));
                    false
                }
            };
        if resumes {
            found.push((id.to_owned(), sortie.to_owned()));
        }
    }
    (found, unread_tasks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_finished_task_routes_are_given_back() {
        let b = json!({"actor":"cron","journal":{"tasks":[
            {"id":"run","state":{"phase":"running"}},
            {"id":"done","state":{"phase":"reported"}},
            {"id":"wait","state":{"phase":"waiting"}},
            {"id":"rej","state":{"phase":"ready"}}
        ]},"threads":[
            {"id":"t1","generation":4,"session":"cron","target":{"kind":"task","id":"run"}},
            {"id":"t2","generation":5,"session":"cron","target":{"kind":"task","id":"done"}},
            {"id":"t3","generation":6,"session":"cron","target":{"kind":"task","id":"wait"}},
            {"id":"t4","generation":7,"session":"cron","target":{"kind":"task","id":"rej"}},
            {"id":"t5","generation":8,"session":"other","target":{"kind":"task","id":"done"}},
            {"id":"t6","generation":9,"session":"cron","target":{"kind":"session","id":"cron"}}
        ]});
        assert_eq!(returnable(&b), [("t2".into(), 5), ("t4".into(), 7)]);
    }

    #[test]
    fn only_owned_current_running_or_newly_corrected_waiting_work_resumes() {
        let read = |board: &Value| {
            let messages = board["comments"].clone();
            stopped(board, |id| {
                assert_eq!(id, "w", "only an owned waiting conversation is read");
                Ok(json!({"comments": messages}))
            })
            .0
        };
        let mut b = json!({"actor":"cron","journal":{"tasks":[
            {"id":"r","state":{"phase":"running"},"current_sortie":"s","sorties":[{"id":"s","owner":"cron"}]},
            {"id":"w","state":{"phase":"waiting"},"current_sortie":"t","sorties":[{"id":"t","owner":"cron"}]},
            {"id":"other","state":{"phase":"running"},"current_sortie":"u","sorties":[{"id":"u","owner":"other"}]}
        ]},"threads":[{"id":"tr","target":{"kind":"task","id":"r"},"session":"cron"},{"id":"tw","target":{"kind":"task","id":"w"},"session":"cron"}],"comments":[{"thread":"tw","actor":"main","acknowledged_by":["cron"]}]});
        assert_eq!(read(&b), [("r".into(), "s".into())]);
        b["comments"][0]["acknowledged_by"] = json!([]);
        assert_eq!(
            read(&b),
            [("r".into(), "s".into()), ("w".into(), "t".into())]
        );
        b["threads"][0]["session"] = json!("other");
        assert_eq!(read(&b), [("w".into(), "t".into())]);
        b["threads"][0]["session"] = json!("cron");
        let (found, unread) = stopped(&b, |_| Err("timed out".into()));
        assert_eq!(found, [("r".into(), "s".into())]);
        assert_eq!(unread, ["w: timed out"]);
    }
}
