use super::{Result, client, generated};
use crate::journal::generated::Phase;
use serde_json::{Value, json};
use std::path::Path;

pub(super) const BEFORE_CLAIM: usize = 5;

pub(super) fn prompt(
    ac: &Path,
    endpoint: &str,
    key: &Path,
    scratch: &str,
    handed: &Stopped,
    not_now: &[String],
) -> String {
    let (task, sortie, branch) = (&handed.task, &handed.sortie, &handed.handoff);
    let blocked = match not_now {
        [] => "none".to_owned(),
        rows => rows[..rows.len().min(8)].join(", "),
    };
    let check = if handed.unread.is_empty() {
        ""
    } else {
        "Compare the incoming messages with the latest wait before planning. For a missing checkpoint, check the exact commit in this task's authorized repository first; require a local branch or checkpoint there, or a successful `git fetch --prune origin` in that repository. Never resume from another repository, a new clone, or a stale remote-tracking ref. If absent locally, fetch from origin and check again before deciding nothing changed. If the blocker and evidence are unchanged and no useful work can proceed, acknowledge the versions you read, keep the existing wait and end this turn without another wait or comment. Otherwise continue."
    };
    let start = match &handed.continues {
        Some(saved) => super::prompt::saved_start(saved, Some(branch)),
        None => format!(
            "Continue on its handoff branch {branch}. Continue from its tip if it exists, otherwise create it."
        ),
    };
    format!(
        "Use the member skill (.agents/skills/member/SKILL.md in this checkout). Takeable now, none: the wake already took this turn's task. Do not take it again or any other task.\n\
         AC is `{}`, ENDPOINT is `{endpoint}` and KEY is {}. Keep all workspace request files and other temporary files in `{scratch}`.\n\
         First work on task {task} with its existing sortie {sortie}. Read its full conversation with `ac workspace task`, never the whole workspace with `show`. {check}\n\
         {start} If another checkout holds the branch, use a detached HEAD at the chosen commit. Keep unfinished commits on a private local branch before leaving the slot. Other members share your session name. Push only verified work authorized for publication, after the required checks, to HEAD:refs/heads/{branch}.\n\
         Acknowledge each incoming current digest you read. Report the result or a new blocker with that sortie. Leave every other running or waiting task alone. Not takeable now, so do not take: {blocked}.",
        ac.display(),
        key.display(),
    )
}

pub(super) fn rows(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

pub(super) fn returnable(board: &Value) -> Vec<(String, u64)> {
    let Some(actor) = board["actor"].as_str() else {
        return Vec::new();
    };
    let tasks = &board["journal"]["tasks"];
    let mut held: Vec<(bool, String, u64)> = rows(&board["threads"])
        .filter(|thread| thread["session"] == actor && thread["target"]["kind"] == "task")
        .filter_map(|thread| {
            let task = rows(tasks).find(|task| task["id"] == thread["target"]["id"])?;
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
) -> (usize, Vec<String>) {
    let Some(actor) = board["actor"].as_str() else {
        return (0, vec!["Board has no actor".into()]);
    };
    let mut refused = Vec::new();
    for (thread, generation) in threads {
        let command = json!({"operation":"return_thread","thread":thread,"generation":generation,"session":actor});
        let digest = crate::storage::digest(thread.as_bytes());
        let request = json!({"key":format!("{actor}-return-{}-{generation}", &digest[..16]),"acting":null,"command":command});
        if let Err(error) = client::acting_call(endpoint, key, None, "commands", Some(&request)) {
            refused.push(format!("{thread}: {error}"));
        }
    }
    (threads.len() - refused.len(), refused)
}

pub(super) type Settled = (Value, Option<Value>, Vec<String>, Vec<(String, u64)>);

pub(super) fn settle_routes(endpoint: &str, key: &Path, board: Value) -> Result<Settled> {
    let mut routes = returnable(&board);
    let later = routes.split_off(routes.len().min(BEFORE_CLAIM));
    let (returned, refused) = give_back(endpoint, key, &board, &routes);
    let after = if returned > 0 {
        Some(crate::next_work::cron_call(endpoint, key)?)
    } else {
        None
    };
    Ok((board, after, refused, later))
}

pub(super) fn open_uncovered(endpoint: &str, key: &Path, board: &Value) -> (Value, Option<Value>) {
    let mission = &board["uncovered"]["mission"];
    match super::next_create::open(endpoint, key, board) {
        Ok(None) => (Value::Null, None),
        Ok(Some(task)) => match crate::next_work::cron_call(endpoint, key) {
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
    rows(&board["journal"]["tasks"])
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
    pub(super) report: Option<Value>,
    pub(super) continues: Option<String>,
}

pub(super) const OFFERS: usize = 3;

impl Stopped {
    pub(super) fn offers(&self, state: &Path, update: Option<fn(usize) -> usize>) -> Result<bool> {
        if self.unread.is_empty() {
            return Ok(true);
        }
        let digest = crate::storage::digest(self.task.as_bytes());
        let path = state.join(format!("cron-offered-{}", &digest[..32]));
        let seen = std::fs::read_to_string(&path).unwrap_or_default();
        let count = |id: &String| seen.lines().filter(|line| *line == id).count();
        let Some(change) = update else {
            return Ok(self.unread.iter().any(|id| count(id) < OFFERS));
        };
        let kept = self
            .unread
            .iter()
            .flat_map(|id| std::iter::repeat_n(id.as_str(), change(count(id))));
        std::fs::write(path, kept.collect::<Vec<_>>().join("\n"))?;
        Ok(true)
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
    rows(&board["journal"]["tasks"])
        .filter_map(|task| {
            let phase = task["state"]["phase"].as_str()?;
            let id = task["id"].as_str()?;
            let sortie = task["current_sortie"].as_str()?;
            let routed = rows(&board["threads"]).any(|t| {
                t["id"] == id
                    && t["target"]["kind"] == "task"
                    && t["target"]["id"] == id
                    && t["session"] == actor
            });
            let unread: Vec<String> =
                serde_json::from_value(task["unread"].clone()).unwrap_or_default();
            let taken =
                rows(&task["sorties"]).find(|s| s["id"] == sortie && s["owner"] == actor)?;
            let (running, waiting) = (phase == "running", phase == "waiting");
            let resumes = generated::cron_resume(running, waiting, !unread.is_empty());
            (routed && resumes && task["works"] != false).then(|| Stopped {
                unread,
                report: task.get("latest_report").cloned(),
                task: id.to_owned(),
                sortie: sortie.to_owned(),
                handoff: super::handoff_branch(actor, id),
                fresh: fresh(&taken["recorded_at"], time::OffsetDateTime::now_utc()),
                continues: task["continues"].as_str().map(str::to_owned),
            })
        })
        .collect()
}

fn blocked(board: &Value) -> impl Iterator<Item = &Value> {
    rows(&board["selection"])
        .filter(|row| row["candidate"] != true && crate::next_work::unstarted(row))
}

pub(super) fn withheld(board: &Value) -> bool {
    blocked(board).next().is_some()
}

pub(super) fn candidates(board: &Value) -> impl Iterator<Item = &Value> {
    rows(&board["selection"]).filter(|row| row["candidate"] == true)
}

pub(super) fn take(
    owner: &str,
    actor: &str,
    endpoint: &str,
    key: &Path,
    row: &Value,
) -> Result<(Stopped, Value)> {
    let task = row["task"].as_str().ok_or("Selection row has no task")?;
    let expected = &row["expected"];
    if !expected.is_object() {
        return Err("Selection row carries no take basis; update the server".into());
    }
    let digest = crate::storage::digest(task.as_bytes());
    let request = json!({"key":format!("take-{}-{}-{}", &digest[..16],
        expected["generation"], expected["revision"]),
        "command":{"operation":"take","task":task,"expected":expected}});
    let credential = key.to_str().ok_or("Invalid credential path")?;
    let receipt = super::wake_files::apply_as(Some(owner), endpoint, credential, None, &request)?;
    let sortie = receipt["result"]["key"]
        .as_str()
        .ok_or("Take receipt has no sortie")?;
    let now = crate::next_work::cron_call(endpoint, key)?;
    stopped(&now)
        .into_iter()
        .find(|s| {
            now["actor"] == actor
                && s.task == task
                && s.sortie == sortie
                && rows(&now["selection"]).any(|r| r["task"] == task && r["phase"] == "running")
        })
        .map(|taken| (taken, now))
        .ok_or_else(|| "Take is no longer current".into())
}

pub(super) fn ready(board: &Value) -> (usize, Vec<String>) {
    let not_now = blocked(board)
        .map(|row| {
            let task = row["task"].as_str().unwrap_or_default();
            let codes: Vec<_> = rows(&row["blocked"])
                .filter_map(|b| b["code"].as_str())
                .collect();
            format!("{task} ({})", codes.join(", "))
        })
        .collect();
    (candidates(board).count(), not_now)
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
        ]},"threads":[{"id":"r","target":{"kind":"task","id":"r"},"session":"cron"},{"id":"w","target":{"kind":"task","id":"w"},"session":"cron"}]});
        let named = |b: &Value| -> Vec<String> {
            let all = stopped(b).into_iter();
            all.map(|s| format!("{} {}", s.task, s.sortie)).collect()
        };
        assert_eq!(named(&b), ["r s"]);
        b["journal"]["tasks"][1]["unread"] = json!(["m1"]);
        assert_eq!(named(&b), ["r s", "w t"]);
        b["threads"][1]["id"] = json!("side");
        assert_eq!(named(&b), ["r s"]);
        b["threads"][1]["id"] = json!("w");
        b["threads"][0]["session"] = json!("other");
        assert_eq!(named(&b), ["w t"]);
    }

    #[test]
    fn a_failed_take_is_retried_with_one_turn_key_and_returns_the_journal_sortie() {
        crate::test_child::in_a_child(|root| {
            let key = root.join("w.key");
            std::fs::write(&key, "w:secret").unwrap();
            let receipt = json!({"result":{"key":"ws-sortie"}}).to_string();
            let wake = |sortie| {
                json!({"actor":"cron","view":"wake",
                "selection":[{"task":"ws-t","phase":"running","route":"mine","candidate":false,"blocked":[{"code":"phase"}]}],
                "own":{"tasks":[{"id":"ws-t","state":{"phase":"running"},"continues":"saved","current_sortie":sortie,"sorties":[{"id":sortie,"owner":"cron"}]}],
                    "threads":[{"id":"ws-t","generation":3,"session":"cron","target":{"kind":"task","id":"ws-t"}}]}}).to_string()
            };
            let (base, requests) = crate::test_http::serve(vec![
                (500, "no".into()),
                (200, receipt.clone()),
                (200, wake("ws-sortie")),
                (200, receipt),
                (200, wake("newer")),
            ]);
            let endpoint = format!("{base}/agent-company");
            let row = json!({"task":"ws-t","expected":{"mission_revision":1,"revision":1,"generation":1},"continues":"stale"});
            let owner = "cron2-b:1:test";
            let attempt = || take(owner, "cron", &endpoint, &key, &row);
            assert!(attempt().is_err());
            let (taken, _) = attempt().unwrap();
            assert_eq!(taken.sortie, "ws-sortie");
            assert_eq!(taken.continues.as_deref(), Some("saved"));
            assert!(
                attempt()
                    .unwrap_err()
                    .to_string()
                    .contains("no longer current")
            );
            let requests = requests.lock().unwrap();
            let parse = |http: &str| {
                let (_, body) = http.split_once("\r\n\r\n").unwrap();
                serde_json::from_str::<Value>(body).unwrap()
            };
            assert_eq!(requests.len(), 5);
            let first = parse(&requests[0]);
            assert_eq!(first, parse(&requests[1]));
            assert_eq!(first["command"]["task"], "ws-t");
            assert_eq!(first["command"]["expected"], row["expected"]);
            let prefix = super::super::wake_files::prefix(owner);
            assert!(first["key"].as_str().unwrap().starts_with(&prefix));
        });
    }

    #[test]
    fn a_take_is_fresh_for_twenty_minutes_and_while_its_time_is_unknown() {
        let now = super::super::super::task_time::timestamp("2026-12-22T01:00:00Z").unwrap();
        let at = |taken: Value| fresh(&taken, now);
        assert!(at(json!("2026-12-22T00:40:01Z")));
        assert!(!at(json!("2026-12-22T00:40:00Z")));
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
        let (count, not_now) = ready(&board);
        assert_eq!(count, 3);
        let expected = &board["selection"].as_array().unwrap()[..3];
        assert!(candidates(&board).eq(expected));
        assert_eq!(not_now, ["h (thread_held)"]);
        let phase_only = json!({"journal": {"tasks": [{"id": "x", "state": {"phase": "ready"}}]}});
        assert_eq!(ready(&phase_only).0, 0);
    }
}
