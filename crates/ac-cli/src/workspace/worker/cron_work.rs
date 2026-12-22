use super::{Result, client, cron::Ended, generated};
use crate::journal::generated::Phase;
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
                        && serde_json::from_value(task["state"]["phase"].clone()).is_ok_and(
                            |phase: Phase| {
                                generated::cron_return(
                                    phase == Phase::Running,
                                    phase == Phase::Waiting,
                                )
                            },
                        )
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

pub(super) fn listed(rows: &[String]) -> String {
    match rows {
        [] => "none".to_owned(),
        _ => rows[..rows.len().min(8)].join(", "),
    }
}

pub(super) fn settle_routes(
    endpoint: &str,
    key: &Path,
    board: Value,
) -> Result<(Value, Option<Value>, Vec<String>)> {
    match give_back(endpoint, key, &board) {
        Ok((0, refused)) => Ok((board, None, refused)),
        Ok((_, refused)) => {
            let after = crate::workspace::next_work::select_call(endpoint, key)?;
            Ok((board, Some(after), refused))
        }
        Err(error) => Ok((board, None, vec![error.to_string()])),
    }
}

pub(super) fn open_uncovered(endpoint: &str, key: &Path, board: &Value) -> (Value, Option<Value>) {
    let mission = &board["uncovered"]["mission"];
    match super::next_create::open(endpoint, key, board) {
        Ok(None) => (Value::Null, None),
        Ok(Some(task)) => match crate::workspace::next_work::select_call(endpoint, key) {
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
    pub(super) unread: Vec<String>,
}

fn offered_path(state: &Path, task: &str) -> std::path::PathBuf {
    let digest = crate::storage::digest(task.as_bytes());
    state.join(format!("cron-offered-{}", &digest[..32]))
}

pub(super) fn unoffered(state: &Path, stopped: Vec<Stopped>) -> Vec<Stopped> {
    stopped
        .into_iter()
        .filter(|s| {
            let seen = std::fs::read_to_string(offered_path(state, &s.task)).unwrap_or_default();
            s.unread.is_empty() || s.unread.iter().any(|id| !seen.lines().any(|l| l == id))
        })
        .collect()
}

pub(super) fn offered(state: &Path, handed: Option<&Stopped>, ended: &Result<Ended>) -> Result<()> {
    if let (Some(handed), Ok(Ended::Exit(Some(0)) | Ended::Wall | Ended::Stalled)) = (handed, ended)
        && !handed.unread.is_empty()
    {
        std::fs::write(offered_path(state, &handed.task), handed.unread.join("\n"))?;
    }
    Ok(())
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
            let id = task["id"].as_str()?;
            let sortie = task["current_sortie"].as_str()?;
            let taken = task["sorties"]
                .as_array()?
                .iter()
                .find(|s| s["id"] == sortie && s["owner"] == actor)?;
            let routed = board["threads"].as_array()?.iter().any(|t| {
                t["target"]["kind"] == "task" && t["target"]["id"] == id && t["session"] == actor
            });
            let unread: Vec<String> = task["unread"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|id| id.as_str().map(str::to_owned))
                .collect();
            let (running, waiting) = (phase == "running", phase == "waiting");
            let resumes = generated::cron_resume(running, waiting, !unread.is_empty());
            (routed && resumes).then(|| Stopped {
                task: id.to_owned(),
                sortie: sortie.to_owned(),
                handoff: super::super::report_commit::handoff_branch(actor, id),
                fresh: fresh(&taken["recorded_at"], time::OffsetDateTime::now_utc()),
                unread,
            })
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Judging {
    pub(super) task: String,
    pub(super) report: String,
    basis: String,
}

#[derive(Debug, Default)]
pub(super) struct Reports {
    /// Reports due for a turn: untried ones oldest first, then the least recently tried.
    pub(super) fresh: Vec<Judging>,
    /// Reports a turn here was handed that are still unjudged.
    pub(super) unjudged: Vec<Judging>,
}

fn judged_path(state: &Path, task: &str) -> std::path::PathBuf {
    let digest = crate::storage::digest(task.as_bytes());
    state.join(format!("cron-judge-{}", &digest[..32]))
}

/// A turn that fails to run through is tried again at once this often, then once an hour, so a
/// report outlives a usage limit or a lost login.
const LIMIT: u32 = 3;
const RETRY: std::time::Duration = std::time::Duration::from_secs(3600);
const FINISHED: &str = "finished";

/// What this machine recorded of this report and its latest correction: `finished`, or the number
/// of turns launched on it.
fn recorded(state: &Path, judging: &Judging) -> Option<String> {
    let record = std::fs::read_to_string(judged_path(state, &judging.task)).ok()?;
    let (end, basis) = record.split_once('\n')?;
    (basis == judging.basis).then(|| end.to_owned())
}

fn due(state: &Path, judging: &Judging, end: Option<&str>) -> bool {
    let waited = || {
        touched(state, judging)
            .and_then(|at| at.elapsed().ok())
            .is_some_and(|age| age >= RETRY)
    };
    match end {
        None => true,
        Some(FINISHED) => false,
        Some(tries) => tries.parse().is_ok_and(|tries: u32| tries < LIMIT) || waited(),
    }
}

/// `hidden`: a slot that may be on the task keeps it from a new turn. `judging`: a turn known to
/// be on it keeps it out of what is shown as unjudged; a slot that recorded nothing hides no
/// report from a person.
pub(super) fn reports(
    state: &Path,
    board: &Value,
    hidden: &dyn Fn(&str) -> bool,
    judging: &dyn Fn(&str) -> bool,
) -> Reports {
    let mut reports = Reports::default();
    for row in board["assess"].as_array().into_iter().flatten() {
        let text = |key: &str| row[key].as_str().unwrap_or("").to_owned();
        let found = Judging {
            task: text("task"),
            report: text("report"),
            basis: text("basis"),
        };
        let end = recorded(state, &found);
        if end.is_some() && !judging(&found.task) {
            reports.unjudged.push(found.clone());
        }
        if !hidden(&found.task) && due(state, &found, end.as_deref()) {
            reports.fresh.push(found);
        }
    }
    // A report that keeps failing must not keep the others from their turn.
    reports
        .fresh
        .sort_by_cached_key(|judging| recorded(state, judging).and(touched(state, judging)));
    reports
}

fn touched(state: &Path, judging: &Judging) -> Option<std::time::SystemTime> {
    std::fs::metadata(judged_path(state, &judging.task))
        .and_then(|meta| meta.modified())
        .ok()
}

fn record(state: &Path, judging: &Judging, end: &str) -> Result<()> {
    std::fs::write(
        judged_path(state, &judging.task),
        format!("{end}\n{}", judging.basis),
    )?;
    Ok(())
}

/// Counted before the launch, so a turn whose wake died is counted too.
pub(super) fn launching_report(state: &Path, handed: &Judging) -> Result<()> {
    let tries: u32 = recorded(state, handed)
        .and_then(|end| end.parse().ok())
        .unwrap_or(0);
    record(state, handed, &(tries.saturating_add(1)).to_string())
}

/// A turn that finished is not offered the same report again, so a report it left unjudged costs
/// no further turn. A failed one is stamped again, so its wait starts when it ends.
pub(super) fn handed_report(state: &Path, handed: &Judging, ended: &Result<Ended>) -> Result<()> {
    let end = match ended {
        Ok(Ended::Exit(Some(0))) => Some(FINISHED.to_owned()),
        _ => recorded(state, handed),
    };
    match end {
        Some(end) => record(state, handed, &end),
        None => Ok(()),
    }
}

/// Shows a person, among the workspace's conditions, the reports a turn left unjudged. It replaces
/// this session's whole set of readings, so a judged report leaves it.
pub(super) fn show_unjudged(
    state: &Path,
    endpoint: &str,
    key: &Path,
    actor: &str,
    unjudged: &[Judging],
) -> Result<()> {
    let shown = state.join("cron-unjudged");
    if unjudged.is_empty() && !shown.exists() {
        return Ok(());
    }
    let readings: Vec<Value> = unjudged
        .iter()
        .take(50)
        .map(|judging| {
            let subject: String = format!("unjudged {}", judging.task)
                .chars()
                .take(120)
                .collect();
            let summary: String = format!(
                "A judge turn was handed {} and no verdict is recorded",
                judging.report
            )
            .chars()
            .take(300)
            .collect();
            json!({"subject": subject.trim(), "level": "attention", "summary": summary.trim()})
        })
        .collect();
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let command =
        json!({"operation":"observe","valid_seconds":3600,"settle_seconds":0,"readings":readings});
    let request =
        json!({"key":format!("{actor}-unjudged-{nonce}"),"acting":null,"command":command});
    client::acting_call(endpoint, key, None, "commands", Some(&request))?;
    if unjudged.is_empty() {
        std::fs::remove_file(shown)?;
    } else {
        std::fs::write(shown, "")?;
    }
    Ok(())
}

pub(super) fn withheld(board: &Value) -> bool {
    board["selection"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|row| {
            row["candidate"] != true
                && row["phase"] == "ready"
                && !row["blocked"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|b| b["code"] == "automatic_incident")
        })
}

pub(super) fn ready(board: &Value) -> (Vec<String>, Vec<String>) {
    let rows = board["selection"].as_array().map_or(&[][..], Vec::as_slice);
    let text = |row: &Value, key: &str| row[key].as_str().unwrap_or("").to_owned();
    let takeable = rows
        .iter()
        .filter(|row| row["candidate"] == true)
        .map(|row| {
            format!(
                "{} ({}, {}{})",
                text(row, "task"),
                text(row, "ground"),
                text(row, "repository"),
                if row["phase"] == "waiting" {
                    ", released wait"
                } else {
                    ""
                }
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
        ]},"threads":[{"id":"tr","target":{"kind":"task","id":"r"},"session":"cron"},{"id":"tw","target":{"kind":"task","id":"w"},"session":"cron"}]});
        let named = |b: &Value| -> Vec<String> {
            let all = stopped(b).into_iter();
            all.map(|s| format!("{} {}", s.task, s.sortie)).collect()
        };
        assert_eq!(named(&b), ["r s"]);
        b["journal"]["tasks"][1]["unread"] = json!(["m1"]);
        assert_eq!(named(&b), ["r s", "w t"]);
        b["threads"][0]["session"] = json!("other");
        assert_eq!(named(&b), ["w t"]);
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

    #[test]
    fn only_selection_candidates_wake_a_member_and_blocked_ready_work_is_named() {
        let board = json!({"selection": [
            {"task": "b", "candidate": true, "phase": "ready", "ground": "recovery", "repository": "ac"},
            {"task": "d", "candidate": true, "phase": "ready", "ground": "goal", "repository": "ac"},
            {"task": "w", "candidate": true, "phase": "waiting", "ground": "recovery", "repository": "ac"},
            {"task": "ws-state-build-1", "candidate": false, "phase": "ready",
                "blocked": [{"code": "automatic_incident"}]},
            {"task": "c", "candidate": false, "phase": "running", "blocked": [{"code": "phase"}]},
        ]});
        let (takeable, not_now) = ready(&board);
        assert_eq!(
            takeable,
            [
                "b (recovery, ac)",
                "d (goal, ac)",
                "w (recovery, ac, released wait)"
            ]
        );
        assert_eq!(not_now, ["ws-state-build-1 (automatic_incident)"]);
        let phase_only = json!({"journal": {"tasks": [{"id": "x", "state": {"phase": "ready"}}]}});
        assert!(ready(&phase_only).0.is_empty());
    }
}
