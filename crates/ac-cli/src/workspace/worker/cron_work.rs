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

fn rows(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

/// The sortie `actor` holds on `task` and the conversations routed to it, as one view shows them.
fn held<'a>(view: &'a Value, task: &'a Value, actor: &str) -> Option<(&'a str, Vec<&'a Value>)> {
    let sortie = task["current_sortie"].as_str()?;
    let owned = rows(&task["sorties"]).any(|s| s["id"] == sortie && s["owner"] == actor);
    let threads: Vec<_> = rows(&view["threads"])
        .filter(|t| t["target"]["kind"] == "task" && t["target"]["id"] == task["id"])
        .filter(|t| t["session"] == actor)
        .map(|t| &t["id"])
        .collect();
    (owned && !threads.is_empty()).then_some((sortie, threads))
}

/// The sortie that a waiting task's own view lets `actor` resume. The board is older than this
/// view, so who holds the task is judged again beside the messages.
fn answered(view: &Value, id: &str, actor: &str) -> Option<String> {
    let task = rows(&view["journal"]["tasks"]).find(|t| t["id"] == id)?;
    let (sortie, threads) = held(view, task, actor)?;
    let unread = |c: &Value| {
        threads.contains(&&c["thread"])
            && c["actor"] != actor
            && c["acknowledged_by"]
                .as_array()
                .is_some_and(|seen| !seen.iter().any(|s| s == actor))
    };
    match task["state"]["phase"].as_str() {
        Some("running") => Some(sortie.to_owned()),
        Some("waiting") if rows(&view["comments"]).any(unread) => Some(sortie.to_owned()),
        _ => None,
    }
}

/// The board carries no messages. A waiting task is stopped only when someone wrote since, so
/// `task_view` reads the conversation of each waiting task this session owns, and of no other.
/// A conversation that cannot be read is named beside the rest and holds back only its own task;
/// after two such reads the controller is not answering, and the rest are named without waiting.
/// The reads begin at `start`, which differs between wakes, so no task is always behind those two.
pub(super) fn stopped(
    board: &Value,
    start: usize,
    task_view: impl Fn(&str) -> Result<Value>,
) -> (Vec<(String, String)>, Vec<String>) {
    let actor = board["actor"].as_str().unwrap_or_default();
    let (mut found, mut waiting) = (Vec::new(), Vec::new());
    for (at, task) in rows(&board["journal"]["tasks"]).enumerate() {
        let (Some(id), Some((sortie, _))) = (task["id"].as_str(), held(board, task, actor)) else {
            continue;
        };
        match task["state"]["phase"].as_str() {
            Some("running") => found.push((at, id.to_owned(), sortie.to_owned())),
            Some("waiting") => waiting.push((at, id)),
            _ => {}
        }
    }
    let mut unread = Vec::new();
    let first = start % waiting.len().max(1);
    waiting.rotate_left(first);
    for (at, id) in waiting {
        if unread.len() >= 2 {
            unread.push(format!("{id}: not read after two failed reads"));
            continue;
        }
        match task_view(id) {
            Ok(view) => {
                found.extend(answered(&view, id, actor).map(|sortie| (at, id.to_owned(), sortie)));
            }
            Err(error) => unread.push(format!("{id}: {error}")),
        }
    }
    found.sort();
    let found = found.into_iter().map(|(_, id, sortie)| (id, sortie));
    (found.collect(), unread)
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
            stopped(board, 0, |id| {
                assert_eq!(id, "w", "only an owned waiting conversation is read");
                Ok(board.clone())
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
        let (found, unread) = stopped(&b, 0, |_| Err("timed out".into()));
        assert_eq!(found, [("r".into(), "s".into())]);
        assert_eq!(unread, ["w: timed out"]);
    }

    #[test]
    fn a_waiting_task_another_member_took_between_the_two_reads_is_not_resumed() {
        let view = |phase: &str, owner: &str, session: &str| {
            json!({"actor":"cron","journal":{"tasks":[
                {"id":"w","state":{"phase":phase},"current_sortie":owner,"sorties":[{"id":"cron","owner":"cron"},{"id":"other","owner":"other"}]}
            ]},"threads":[{"id":"tw","target":{"kind":"task","id":"w"},"session":session}],
            "comments":[{"thread":"tw","actor":"main","acknowledged_by":[]}]})
        };
        let board = view("waiting", "cron", "cron");
        let after = |now: Value| stopped(&board, 0, |_| Ok(now.clone())).0;
        assert_eq!(after(board.clone()), [("w".into(), "cron".into())]);
        assert!(after(view("waiting", "other", "other")).is_empty());
        assert!(after(view("waiting", "cron", "other")).is_empty());
        assert!(after(view("ready", "cron", "cron")).is_empty());
    }

    #[test]
    fn two_tasks_that_never_read_do_not_hide_a_third_from_every_wake() {
        let ids = ["a", "b", "c"];
        let tasks = ids.map(|id| json!({"id":id,"state":{"phase":"waiting"},"current_sortie":"s","sorties":[{"id":"s","owner":"cron"}]}));
        let threads =
            ids.map(|id| json!({"id":id,"target":{"kind":"task","id":id},"session":"cron"}));
        let board = json!({"actor":"cron","journal":{"tasks":tasks},"threads":threads,"comments":[{"thread":"c","actor":"main","acknowledged_by":[]}]});
        let wake = |start| {
            stopped(&board, start, |id| {
                if id == "c" {
                    Ok(board.clone())
                } else {
                    Err("timed out".into())
                }
            })
        };
        assert_eq!(wake(0).0, []);
        assert_eq!(wake(0).1.len(), 3, "a task left unread is still named");
        assert_eq!(wake(1).0, [("c".into(), "s".into())]);
        assert_eq!(wake(2).0, [("c".into(), "s".into())]);
    }
}
