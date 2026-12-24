use super::{Result, client, cron::Ended, generated};
use crate::journal::generated::Phase;
use serde_json::{Value, json};
use std::path::Path;

pub(super) const BEFORE_CLAIM: usize = 5;

const LINE: &str = "Use the member skill (.agents/skills/member/SKILL.md in this checkout) to advance the team along its goals: no task is assigned, so take one ready task listed below (or continue one that stopped), reading it with `ac workspace task` and never the whole workspace with `show`, carry it to a report or a wait, then end your turn. If a take is refused because another member took it first, take another.";

pub(super) struct Turn<'a> {
    pub ac: &'a Path,
    pub endpoint: &'a str,
    pub key: &'a Path,
    pub scratch: &'a str,
    pub stopped: Option<&'a Stopped>,
    pub tasks: &'a [String],
    pub not_now: &'a [String],
}

pub(super) fn prompt(turn: &Turn) -> String {
    let Turn {
        ac,
        endpoint,
        key,
        scratch,
        stopped,
        tasks,
        not_now,
    } = turn;
    let (opening, resume) = match stopped {
        Some(Stopped {
            task,
            sortie,
            handoff: branch,
            continues,
            ..
        }) => (
            LINE.to_owned(),
            format!(
                "First continue the stopped task {task} with its existing sortie {sortie} {}; if Git refuses the branch because another work copy holds it, work on a detached HEAD at its tip and push HEAD:refs/heads/{branch}. Read its full task conversation and acknowledge each incoming current digest before reporting or waiting with that sortie; do not take it again.",
                continues.as_ref().map_or_else(
                    || format!("from the saved commits of its handoff branch {branch}"),
                    |saved| format!(
                        "from its saved commit {saved}: git fetch, then use the tip of its handoff branch {branch} only if `git merge-base --is-ancestor {saved} origin/{branch}` succeeds, else check out {saved}; if origin lacks it, wait and say so"
                    )
                )
            ),
        ),
        None => (
            LINE.replace(" (or continue one that stopped)", ""),
            "Take only a ready task. Read its full task conversation and acknowledge each incoming current digest before reporting or waiting.".to_owned(),
        ),
    };
    format!(
        "{opening}\nAC is `{}`, ENDPOINT is `{endpoint}` and KEY is {}. Write all workspace request files and other temporary files in `{scratch}`, not in the checkout. {resume} Leave every other running or waiting task alone: a live member may hold it. Other members run under your session name at the same time, so commit on and push only your task's handoff branch, which your take receipt names as handoff. Takeable now, best first by the shared selection (first {} of {}): {}. A listed released wait is ready too. Take a task with `ac workspace apply` from this checkout. When its receipt has `continues`, do what that says first. Not takeable now, so do not take: {}. If a take is refused, read `{} workspace select {endpoint} {}` again and take its first candidate.",
        ac.display(),
        key.display(),
        tasks.len().min(8),
        tasks.len(),
        listed(tasks),
        listed(not_now),
        ac.display(),
        key.display(),
    )
}

pub(super) fn returnable(board: &Value) -> Vec<(String, u64)> {
    let Some(actor) = board["actor"].as_str() else {
        return Vec::new();
    };
    let tasks = board["journal"]["tasks"].as_array();
    let mut held: Vec<(bool, String, u64)> = board["threads"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|thread| thread["session"] == actor && thread["target"]["kind"] == "task")
        .filter_map(|thread| {
            let task = tasks?
                .iter()
                .find(|task| task["id"] == thread["target"]["id"])?;
            let phase: Phase = serde_json::from_value(task["state"]["phase"].clone()).ok()?;
            if !generated::cron_return(phase == Phase::Running, phase == Phase::Waiting) {
                return None;
            }
            Some((
                phase != Phase::Ready,
                thread["id"].as_str()?.to_owned(),
                thread["generation"].as_u64()?,
            ))
        })
        .collect();
    held.sort_by_key(|(later, ..)| *later);
    held.into_iter()
        .map(|(_, thread, generation)| (thread, generation))
        .collect()
}

pub(super) fn give_back(
    endpoint: &str,
    key: &Path,
    board: &Value,
    threads: &[(String, u64)],
) -> Result<(usize, Vec<String>)> {
    let actor = board["actor"].as_str().ok_or("Board has no actor")?;
    let mut refused = Vec::new();
    for (thread, generation) in threads {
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

pub(super) fn give_back_or_say(
    endpoint: &str,
    key: &Path,
    board: &Value,
    threads: &[(String, u64)],
) -> (usize, Vec<String>) {
    give_back(endpoint, key, board, threads).unwrap_or_else(|error| (0, vec![error.to_string()]))
}

pub(super) type Settled = (Value, Option<Value>, Vec<String>, Vec<(String, u64)>);

pub(super) fn settle_routes(endpoint: &str, key: &Path, board: Value) -> Result<Settled> {
    let mut routes = returnable(&board);
    let later = routes.split_off(routes.len().min(BEFORE_CLAIM));
    let (returned, refused) = give_back_or_say(endpoint, key, &board, &routes);
    let after = if returned > 0 {
        Some(crate::workspace::next_work::cron_call(endpoint, key)?)
    } else {
        None
    };
    Ok((board, after, refused, later))
}

pub(super) fn open_uncovered(endpoint: &str, key: &Path, board: &Value) -> (Value, Option<Value>) {
    let mission = &board["uncovered"]["mission"];
    match super::next_create::open(endpoint, key, board) {
        Ok(None) => (Value::Null, None),
        Ok(Some(task)) => match crate::workspace::next_work::cron_call(endpoint, key) {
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
    pub(super) report: Option<String>,
    pub(super) continues: Option<String>,
}

const OFFERS: usize = 3;

fn times(seen: &str, id: &str) -> usize {
    seen.lines().filter(|line| *line == id).count()
}

fn offered_path(state: &Path, task: &str) -> std::path::PathBuf {
    let digest = crate::storage::digest(task.as_bytes());
    state.join(format!("cron-offered-{}", &digest[..32]))
}

pub(super) fn unoffered(state: &Path, stopped: Vec<Stopped>) -> (Vec<Stopped>, Vec<Stopped>) {
    stopped.into_iter().partition(|s| {
        let seen = std::fs::read_to_string(offered_path(state, &s.task)).unwrap_or_default();
        s.unread.is_empty() || s.unread.iter().any(|id| times(&seen, id) < OFFERS)
    })
}

pub(super) fn offer(
    state: &Path,
    handed: Option<&Stopped>,
    next: impl Fn(usize) -> usize,
) -> Result<()> {
    let Some(handed) = handed.filter(|handed| !handed.unread.is_empty()) else {
        return Ok(());
    };
    let path = offered_path(state, &handed.task);
    let seen = std::fs::read_to_string(&path).unwrap_or_default();
    let kept = (handed.unread.iter())
        .flat_map(|id| std::iter::repeat_n(id.as_str(), next(times(&seen, id))));
    std::fs::write(path, kept.collect::<Vec<_>>().join("\n"))?;
    Ok(())
}

pub(super) fn offered(
    state: &Path,
    handed: Option<&Stopped>,
    ended: &Result<Ended>,
    after: Option<&Value>,
) -> Result<()> {
    let answered = handed.is_some_and(|handed| {
        let tasks = after.and_then(|board| board["journal"]["tasks"].as_array());
        let now = tasks.and_then(|tasks| tasks.iter().find(|t| t["id"] == handed.task.as_str()));
        now.is_some_and(|now| now["latest_report"].as_str() != handed.report.as_deref())
    });
    match ended {
        Ok(Ended::Exit(Some(0)) | Ended::Wall | Ended::Stalled) if answered => {
            offer(state, handed, |_| OFFERS)
        }
        Ok(Ended::Exit(Some(0)) | Ended::Wall | Ended::Stalled) => Ok(()),
        _ => offer(state, handed, |count| count.saturating_sub(1)),
    }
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
            (routed && resumes && task["works"] != false).then(|| Stopped {
                task: id.to_owned(),
                sortie: sortie.to_owned(),
                handoff: super::super::report_commit::handoff_branch(actor, id),
                fresh: fresh(&taken["recorded_at"], time::OffsetDateTime::now_utc()),
                unread,
                report: task["latest_report"].as_str().map(str::to_owned),
                continues: task["continues"].as_str().map(str::to_owned),
            })
        })
        .collect()
}

pub(super) fn withheld(board: &Value) -> bool {
    board["selection"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|row| row["candidate"] != true && crate::workspace::next_work::unstarted(row))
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
        .filter(|row| row["candidate"] != true && crate::workspace::next_work::unstarted(row))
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
        assert_eq!(returnable(&b), [("t4".into(), 7), ("t2".into(), 5)]);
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
    fn an_unacknowledged_message_is_offered_three_times_and_a_new_one_again() {
        let state = tempfile::tempdir().unwrap();
        let waiting = |unread: &[&str]| Stopped {
            task: "w".into(),
            sortie: "s".into(),
            handoff: "h".into(),
            fresh: false,
            unread: unread.iter().map(|id| (*id).into()).collect(),
            report: Some("before".into()),
            continues: None,
        };
        let left = |unread: &[&str]| unoffered(state.path(), vec![waiting(unread)]).0.len();
        for ended in [Ended::Exit(Some(0)), Ended::Wall, Ended::Stalled] {
            assert_eq!(left(&["m1"]), 1, "offered again while unacknowledged");
            let m1 = waiting(&["m1"]);
            offer(state.path(), Some(&m1), |count| count + 1).unwrap();
            offered(state.path(), Some(&m1), &Ok(ended), None).unwrap();
        }
        assert_eq!(
            left(&["m1"]),
            0,
            "the bound stops a message nobody acknowledges"
        );
        assert_eq!(left(&["m1", "m2"]), 1);
        let rewaited = json!({"journal": {"tasks": [{"id": "w", "latest_report": "after"}]}});
        let ended = Ok(Ended::Exit(Some(0)));
        offered(
            state.path(),
            Some(&waiting(&["m2"])),
            &ended,
            Some(&rewaited),
        )
        .unwrap();
        assert_eq!(left(&["m2"]), 0, "a turn that posted a new wait handled it");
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
            {"task": "h", "candidate": false, "phase": "ready",
                "blocked": [{"code": "thread_held"}]},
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
        assert_eq!(not_now, ["h (thread_held)"]);
        let phase_only = json!({"journal": {"tasks": [{"id": "x", "state": {"phase": "ready"}}]}});
        assert!(ready(&phase_only).0.is_empty());
    }
}
