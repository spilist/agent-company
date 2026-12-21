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

pub(super) fn released(board: &Value) -> std::collections::HashSet<String> {
    use crate::journal::{generated::Phase, prerequisites, types::Task};
    let tasks = board["journal"]["tasks"].as_array();
    let current = |id: &str| -> Option<(Phase, u64)> {
        let task = tasks?.iter().find(|t| t["id"] == id)?;
        Some((
            serde_json::from_value(task["state"]["phase"].clone()).ok()?,
            task["state"]["revision"].as_u64()?,
        ))
    };
    let undecided: std::collections::HashSet<&str> = board["goals"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|g| g["work"].as_array())
        .flatten()
        .filter(|w| w["undecided"] == true)
        .filter_map(|w| w["task"].as_str())
        .collect();
    tasks
        .into_iter()
        .flatten()
        .filter(|task| task["state"]["phase"] == "waiting")
        .filter(|task| {
            task["id"]
                .as_str()
                .is_some_and(|id| !undecided.contains(id))
        })
        .filter_map(|task| serde_json::from_value::<Task>(task.clone()).ok())
        .filter(|task| prerequisites::released(task, current))
        .map(|task| task.id)
        .collect()
}

/// Whether a main or commander message may continue this waiting task: the same rule as the
/// message restart, so an earlier hold of the sortie still open keeps the owner from being woken.
fn message_continuable(board: &Value, task: &Value) -> bool {
    use crate::journal::{generated::Phase, types::Task};
    let tasks = board["journal"]["tasks"].as_array();
    let current = |id: &str| -> Option<(Phase, u64)> {
        let task = tasks?.iter().find(|t| t["id"] == id)?;
        Some((
            serde_json::from_value(task["state"]["phase"].clone()).ok()?,
            task["state"]["revision"].as_u64()?,
        ))
    };
    serde_json::from_value::<Task>(task.clone())
        .is_ok_and(|task| super::resume::message_restartable(&task, current))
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
            if phase == "waiting" && !message_continuable(board, task) {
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
            let main = &board["main_brief"]["main_session"];
            let at = |v: &Value| v.as_str().and_then(crate::workspace::task_time::timestamp);
            let waited = task["reports"]
                .as_array()
                .and_then(|reports| reports.iter().find(|r| r["id"] == task["latest_report"]))
                .and_then(|r| at(&r["recorded_at"]));
            if phase == "waiting"
                && !board["comments"].as_array()?.iter().any(|c| {
                    c["thread"].as_str().is_some_and(|t| threads.contains(&t))
                        && c["actor"] != actor
                        && (c["actor"] == "commander" || (c["actor"] == *main && !main.is_null()))
                        && at(&c["recorded_at"]).max(at(&c["amended"]["at"])) > waited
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
        ]},"main_brief":{"main_session":"main"},"threads":[{"id":"tr","target":{"kind":"task","id":"r"},"session":"cron"},{"id":"tw","target":{"kind":"task","id":"w"},"session":"cron"}],"comments":[{"thread":"tw","actor":"main","acknowledged_by":["cron"],"recorded_at":"2026-12-21T01:00:00Z"},{"thread":"tw","actor":"peer","acknowledged_by":[],"recorded_at":"2026-12-21T01:00:00Z"},{"thread":"tw","actor":"commander","acknowledged_by":[],"recorded_at":"2026-12-20T23:00:00Z"}]});
        let mut w = task("w", "waiting", 1);
        w["current_sortie"] = json!("t");
        w["sorties"] = json!([{"id":"t","owner":"cron","basis":{"mission_revision":1,"revision":1,"generation":1},"recorded_at":"2026-12-20T00:00:00Z"}]);
        w["latest_report"] = json!("ws-plain");
        w["reports"] = json!([wait("ws-plain", json!([]))]);
        b["journal"]["tasks"][1] = w;
        assert_eq!(stopped(&b), [("r".into(), "s".into())]);
        b["comments"][0]["acknowledged_by"] = json!([]);
        assert_eq!(
            stopped(&b),
            [("r".into(), "s".into()), ("w".into(), "t".into())]
        );
        b["threads"][0]["session"] = json!("other");
        assert_eq!(stopped(&b), [("w".into(), "t".into())]);
        b["comments"][2]["amended"] = json!({"at":"2026-12-21T02:00:00Z"});
        b["comments"][0]["acknowledged_by"] = json!(["cron"]);
        assert_eq!(stopped(&b), [("w".into(), "t".into())]);
        b["comments"][2]["amended"] = Value::Null;
        assert!(stopped(&b).is_empty());
        b["comments"][0]["acknowledged_by"] = json!([]);
        b["journal"]["tasks"][1]["latest_report"] = json!("ws-wait");
        b["journal"]["tasks"][1]["reports"] =
            json!([wait("ws-wait", json!([{"task":"r","revision":1}]))]);
        assert!(stopped(&b).is_empty());
        // A prose wait over an earlier hold on r: main's unread message does not wake the owner
        // while r is open or revised, and does once r is accepted at the recorded revision.
        b["journal"]["tasks"][1]["latest_report"] = json!("ws-plain");
        b["journal"]["tasks"][1]["reports"] = json!([
            wait("ws-wait", json!([{"task":"r","revision":1}])),
            wait("ws-plain", json!([]))
        ]);
        assert!(stopped(&b).is_empty());
        b["journal"]["tasks"][0]["state"] = json!({"phase":"accepted","revision":2});
        assert!(stopped(&b).is_empty());
        b["journal"]["tasks"][0]["state"] = json!({"phase":"accepted","revision":1});
        assert_eq!(stopped(&b), [("w".into(), "t".into())]);
    }

    fn wait(id: &str, after: Value) -> Value {
        json!({"id":id,"sortie":"t","basis":{"mission_revision":1,"revision":1,"generation":1},
            "actor":"cron","outcome":"waiting","summary":"r","resume_when":"w","evidence":[],
            "after":after,"recorded_at":"2026-12-21T00:00:00Z"})
    }

    fn task(id: &str, phase: &str, revision: u64) -> Value {
        json!({"id":id,"mission":"m","state":{"phase":phase,"revision":revision,"generation":1},
            "current_sortie":null,"latest_report":null,"reference":null,
            "revisions":[],"sorties":[],"reports":[],"assessments":[]})
    }

    #[test]
    fn a_wait_is_ready_for_any_member_exactly_when_its_prerequisites_are_accepted_as_recorded() {
        let mut waiter = task("w", "waiting", 1);
        waiter["latest_report"] = json!("ws-wait");
        waiter["reports"] = json!([{"id":"ws-wait","sortie":"s","basis":{"mission_revision":1,"revision":1,"generation":1},
            "actor":"gone","outcome":"waiting","summary":"r","resume_when":"p accepted","evidence":[],
            "after":[{"task":"p","revision":2}],"recorded_at":"2026-12-21T00:00:00Z"}]);
        let board = |w: &Value, p: Value| json!({"journal":{"tasks":[w.clone(), p, task("r", "ready", 1)]}});
        let ready = |w: &Value, p| super::super::cron::ready(&board(w, p));
        assert_eq!(ready(&waiter, task("p", "reported", 2)), ["r"]);
        assert_eq!(ready(&waiter, task("p", "accepted", 2)), ["w", "r"]);
        assert_eq!(ready(&waiter, task("p", "accepted", 3)), ["r"]);
        waiter["reports"][0]["outcome"] = json!("uncertain");
        assert_eq!(ready(&waiter, task("p", "accepted", 2)), ["r"]);
    }
}
