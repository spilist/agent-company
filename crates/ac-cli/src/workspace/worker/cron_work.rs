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

pub(super) fn read_waiting(
    board: &mut Value,
    start: usize,
    read: impl Fn(&str) -> Result<Value>,
) -> Vec<String> {
    let actor = board["actor"].clone();
    let mut waiting: Vec<String> = rows(&board["journal"]["tasks"])
        .filter(|task| task["state"]["phase"] == "waiting")
        .filter(|task| {
            rows(&task["sorties"]).any(|s| s["id"] == task["current_sortie"] && s["owner"] == actor)
        })
        .filter_map(|task| task["id"].as_str().map(str::to_owned))
        .collect();
    let first = start % waiting.len().max(1);
    waiting.rotate_left(first);
    let (mut comments, mut unread) = (Vec::new(), Vec::new());
    for id in waiting {
        if unread.len() >= 2 {
            unread.push(format!("{id}: not read after two failed reads"));
            continue;
        }
        let view = match read(&id) {
            Ok(view) => view,
            Err(error) => {
                unread.push(format!("{id}: {error}"));
                continue;
            }
        };
        let about = |thread: &Value| thread["target"] == json!({"kind":"task","id":id});
        if let Some(tasks) = board["journal"]["tasks"].as_array_mut()
            && let Some(task) = tasks.iter_mut().find(|task| task["id"] == id.as_str())
            && let Some(now) = rows(&view["journal"]["tasks"]).find(|t| t["id"] == id.as_str())
        {
            *task = now.clone();
        }
        if let Some(threads) = board["threads"].as_array_mut() {
            threads.retain(|thread| !about(thread));
            threads.extend(rows(&view["threads"]).filter(|t| about(t)).cloned());
        }
        comments.extend(rows(&view["comments"]).cloned());
    }
    board["comments"] = Value::Array(comments);
    unread
}

pub(super) fn sorties(board: &Value) -> Vec<String> {
    board["journal"]["tasks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|task| task["state"]["phase"] == "running" || task["state"]["phase"] == "waiting")
        .filter_map(|task| task["current_sortie"].as_str().map(str::to_owned))
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Stopped {
    pub(super) task: String,
    pub(super) sortie: String,
    pub(super) handoff: String,
    pub(super) fresh: bool,
}

const PLACED: time::Duration = time::Duration::minutes(20);

fn fresh(taken: &Value, now: time::OffsetDateTime) -> bool {
    taken
        .as_str()
        .and_then(super::super::task_time::timestamp)
        .is_none_or(|taken| now - taken < PLACED)
}

pub(super) fn stopped(board: &Value) -> Vec<Stopped> {
    let Some(actor) = board["actor"].as_str() else {
        return Vec::new();
    };
    board["journal"]["tasks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|task| {
            let phase = task["state"]["phase"].as_str()?;
            if phase != "running" && phase != "waiting" {
                return None;
            }
            let id = task["id"].as_str()?;
            let sortie = task["current_sortie"].as_str()?;
            let taken = task["sorties"]
                .as_array()?
                .iter()
                .find(|s| s["id"] == sortie && s["owner"] == actor)?;
            let threads: Vec<&str> = board["threads"]
                .as_array()?
                .iter()
                .filter(|t| {
                    t["target"]["kind"] == "task"
                        && t["target"]["id"] == id
                        && t["session"] == actor
                })
                .filter_map(|t| t["id"].as_str())
                .collect();
            if threads.is_empty() {
                return None;
            }
            if phase == "waiting"
                && !board["comments"].as_array()?.iter().any(|c| {
                    c["thread"].as_str().is_some_and(|t| threads.contains(&t))
                        && c["actor"] != actor
                        && c["acknowledged_by"]
                            .as_array()
                            .is_some_and(|seen| !seen.iter().any(|s| s == actor))
                })
            {
                return None;
            }
            Some(Stopped {
                task: id.to_owned(),
                sortie: sortie.to_owned(),
                handoff: super::super::report_commit::handoff_branch(actor, id),
                fresh: fresh(&taken["recorded_at"], time::OffsetDateTime::now_utc()),
            })
        })
        .collect()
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
        let mut b = json!({"actor":"cron","journal":{"tasks":[
            {"id":"r","state":{"phase":"running"},"current_sortie":"s","sorties":[{"id":"s","owner":"cron"}]},
            {"id":"w","state":{"phase":"waiting"},"current_sortie":"t","sorties":[{"id":"t","owner":"cron"}]},
            {"id":"other","state":{"phase":"running"},"current_sortie":"u","sorties":[{"id":"u","owner":"other"}]}
        ]},"threads":[{"id":"tr","target":{"kind":"task","id":"r"},"session":"cron"},{"id":"tw","target":{"kind":"task","id":"w"},"session":"cron"}],"comments":[{"thread":"tw","actor":"main","acknowledged_by":["cron"]}]});
        let named = |b: &Value| -> Vec<String> {
            let all = stopped(b).into_iter();
            all.map(|s| format!("{} {}", s.task, s.sortie)).collect()
        };
        assert_eq!(named(&b), ["r s"]);
        b["comments"][0]["acknowledged_by"] = json!([]);
        assert_eq!(named(&b), ["r s", "w t"]);
        b["threads"][0]["session"] = json!("other");
        assert_eq!(named(&b), ["w t"]);
    }

    #[test]
    fn a_waiting_task_is_judged_by_its_own_read() {
        let view = |owner: &str, session: &str| {
            json!({"actor":"cron","journal":{"tasks":[
                {"id":"w","state":{"phase":"waiting"},"current_sortie":owner,"sorties":[{"id":"cron","owner":"cron"},{"id":"other","owner":"other"}]}
            ]},"threads":[{"id":"tw","target":{"kind":"task","id":"w"},"session":session}],
            "comments":[{"thread":"tw","actor":"main","acknowledged_by":[]}]})
        };
        let after = |now: Result<Value>| {
            let mut board = view("cron", "cron");
            board.as_object_mut().unwrap().remove("comments");
            assert!(
                stopped(&board).is_empty(),
                "the board read names no message"
            );
            let now = std::cell::RefCell::new(Some(now));
            let unread = read_waiting(&mut board, 7, |id| {
                assert_eq!(id, "w");
                now.borrow_mut().take().unwrap()
            });
            let found: Vec<String> = stopped(&board).into_iter().map(|s| s.task).collect();
            (found, unread)
        };
        assert_eq!(after(Ok(view("cron", "cron"))).0, ["w"]);
        assert!(after(Ok(view("other", "other"))).0.is_empty());
        assert!(after(Ok(view("cron", "other"))).0.is_empty());
        let (found, unread) = after(Err("timed out".into()));
        assert!(found.is_empty());
        assert_eq!(unread, ["w: timed out"]);
    }

    #[test]
    fn a_take_stays_fresh_for_twenty_minutes_and_while_its_time_is_unknown() {
        let now = super::super::super::task_time::timestamp("2026-12-22T01:00:00Z").unwrap();
        let at = |taken: Value| fresh(&taken, now);
        assert!(at(json!("2026-12-22T00:40:01Z")));
        assert!(!at(json!("2026-12-22T00:40:00Z")));
        assert!(at(json!("2026-12-22T01:05:00Z")));
        assert!(at(json!("not a time")));
        assert!(at(Value::Null));
    }
}
