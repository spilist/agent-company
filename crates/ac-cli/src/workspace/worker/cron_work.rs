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
                    // Only a known phase with no live sortie gives the route back.
                    task["id"] == thread["target"]["id"]
                        && ["ready", "reported", "accepted", "cancelled"]
                            .contains(&task["state"]["phase"].as_str().unwrap_or(""))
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

pub(super) fn stopped(board: &Value) -> Vec<(String, String)> {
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
            if !task["sorties"]
                .as_array()?
                .iter()
                .any(|s| s["id"] == sortie && s["owner"] == actor)
            {
                return None;
            }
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
            Some((id.to_owned(), sortie.to_owned()))
        })
        .collect()
}

/// The takeable work in the shared selection order (`selection::rows`), each with its ground and
/// repository, and the ready work a member must not take now with the reason.
pub(super) fn ready(board: &Value) -> (Vec<String>, Vec<String>) {
    let rows = board["selection"].as_array().map_or(&[][..], Vec::as_slice);
    let text = |row: &Value, key: &str| row[key].as_str().unwrap_or("").to_owned();
    let takeable = rows
        .iter()
        .filter(|row| row["candidate"] == true)
        .map(|row| {
            format!(
                "{} ({}, {})",
                text(row, "task"),
                text(row, "ground"),
                text(row, "repository")
            )
        })
        .collect();
    let not_now = rows
        .iter()
        .filter(|row| row["candidate"] != true && row["phase"] == "ready")
        .map(|row| {
            let codes: Vec<String> = row["blocked"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|b| text(b, "code"))
                .collect();
            format!("{} ({})", text(row, "task"), codes.join(", "))
        })
        .collect();
    (takeable, not_now)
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
        assert_eq!(stopped(&b), [("r".into(), "s".into())]);
        b["comments"][0]["acknowledged_by"] = json!([]);
        assert_eq!(
            stopped(&b),
            [("r".into(), "s".into()), ("w".into(), "t".into())]
        );
        b["threads"][0]["session"] = json!("other");
        assert_eq!(stopped(&b), [("w".into(), "t".into())]);
    }

    #[test]
    fn only_selection_candidates_wake_a_member_and_blocked_ready_work_is_named() {
        let board = json!({"selection": [
            {"task": "b", "candidate": true, "phase": "ready", "ground": "recovery", "repository": "ac"},
            {"task": "d", "candidate": true, "phase": "ready", "ground": "goal", "repository": "ac"},
            {"task": "ws-state-build-1", "candidate": false, "phase": "ready",
                "blocked": [{"code": "automatic_incident"}]},
            {"task": "c", "candidate": false, "phase": "running", "blocked": [{"code": "phase"}]},
        ]});
        let (takeable, not_now) = ready(&board);
        assert_eq!(takeable, ["b (recovery, ac)", "d (goal, ac)"]);
        assert_eq!(not_now, ["ws-state-build-1 (automatic_incident)"]);
        // A ready task without a selection row (an older server, or phase alone) wakes nobody.
        let phase_only = json!({"journal": {"tasks": [{"id": "x", "state": {"phase": "ready"}}]}});
        assert!(ready(&phase_only).0.is_empty());
    }
}
