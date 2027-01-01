use super::{Result, generated};
use crate::slots;
use serde_json::Value;

pub(crate) type SeatView = fn(&rusqlite::Connection, &std::path::Path, &str) -> Result<Value>;
pub(crate) type LandingLoad = fn(&rusqlite::Connection) -> Result<u64>;

pub(super) const STATE: &str = "state?seat=true";

pub(super) fn waiting(task: &Value) -> Option<&str> {
    task["latest_report"]
        .as_str()
        .filter(|_| task["state"]["phase"] == "waiting")
}

pub(super) fn candidates(view: &Value, main: &str) -> Vec<String> {
    let tasks = view["journal"]["tasks"].as_array();
    let threads = view["threads"].as_array();
    let questions = view["questions"].as_array();
    let goals = view["goals"].as_array();
    let sessions = view["sessions"].as_array();
    let (Some(tasks), Some(threads), Some(questions), Some(goals), Some(sessions)) =
        (tasks, threads, questions, goals, sessions)
    else {
        return Vec::new();
    };
    let registered: std::collections::HashSet<&str> = sessions
        .iter()
        .filter_map(|session| session["id"].as_str())
        .collect();
    let mut out: Vec<String> = Vec::new();
    for task in tasks {
        let id = task["id"].as_str().unwrap_or("");
        let released = waiting(task).is_some()
            && view["released"]
                .as_array()
                .is_some_and(|ids| ids.contains(&task["id"]));
        let ready = task["state"]["phase"] == "ready" || released;
        let taken = !released && !task["current_sortie"].is_null();
        if id.is_empty() || !generated::seat_candidate(ready, taken, false, false, true, true) {
            continue;
        }
        let target = serde_json::json!({"kind":"task","id":id});
        let Some(thread) = threads.iter().find(|t| t["target"] == target) else {
            continue;
        };
        let held = thread["hold_seconds"].as_u64().unwrap_or(0) > 0;
        if !generated::seat_candidate(ready, taken, held, false, true, true) {
            continue;
        }
        let about = |q: &Value| {
            q["thread"].as_str().is_some_and(|th| {
                threads
                    .iter()
                    .find(|t| t["id"].as_str() == Some(th))
                    .is_some_and(|t| t["target"] == target)
            }) || q["affects"].as_array().is_some_and(|a| a.contains(&target))
        };
        let live = |q: &Value| {
            about(q)
                && q["answer"].is_null()
                && match q["state"].as_str() {
                    Some(state) => matches!(state, "waiting" | "yours"),
                    None => q["current"] == true,
                }
        };
        let stale = |q: &Value| {
            about(q)
                && q["answer"].is_null()
                && match q["state"].as_str() {
                    Some(state) => state == "stale",
                    None => q["current"] == false,
                }
        };
        let predecessor = questions.iter().any(live);
        let stale_here = questions.iter().any(stale);
        let mission = task["mission"].as_str().unwrap_or("");
        let goal_ok = goals.iter().any(|g| {
            g["mission"] == mission
                && g["work"].as_array().is_some_and(|w| {
                    w.iter()
                        .any(|x| x["task"] == id && (x["undecided"] == false || stale_here))
                })
        });
        let routed = match thread["session"].as_str() {
            None => true,
            Some(session) => released || session == main || !registered.contains(session),
        };
        if generated::seat_candidate(ready, taken, held, predecessor, routed, goal_ok) {
            out.push(id.to_owned());
        }
    }
    let order = view["order"].as_array().map_or(&[][..], Vec::as_slice);
    out.sort_by_key(|id| order.iter().position(|o| o == id).unwrap_or(usize::MAX));
    out
}
pub(super) fn available(
    view: &Value,
    main: &str,
    landing: impl FnOnce() -> Result<u64>,
) -> Result<(Vec<String>, bool)> {
    let mut list = candidates(view, main);
    let before = list.len();
    if before > 0 && generated::landing_full(landing()?) {
        list.retain(|id| {
            super::repository(view, &serde_json::json!(id)).is_ok_and(|slug| slug != "ac")
        });
    }
    let blocked = before > 0 && list.is_empty();
    Ok((list, blocked))
}

pub(super) fn free_slots() -> Result<usize> {
    slots::availability().map(|(free, _)| free)
}

pub(super) fn attempt_basis(task: &Value) -> &str {
    let rejected = task["assessments"]
        .as_array()
        .and_then(|a| a.last())
        .filter(|a| a["verdict"] == "reject")
        .and_then(|a| a["report"].as_str());
    let latest = task["latest_report"].as_str();
    let prior = task["reports"]
        .as_array()
        .and_then(|r| r.iter().rev().find(|r| r["outcome"] != "returned"))
        .and_then(|r| r["id"].as_str());
    latest.or(prior).or(rejected).unwrap_or_default()
}

#[cfg(test)]
#[path = "seat_tests.rs"]
mod tests;
