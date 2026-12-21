use super::{Result, dangling, generated, observed, premortem};
use crate::journal::Journal;
use crate::workspace::{
    board,
    types::{QuestionView, Thread},
};
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

use super::goal_check_types::LATE_AFTER;
pub use super::goal_check_types::{CheckItem, GoalCheck, Hold, Move};

fn unobserved(at: Option<String>, age: Option<u64>, uncertain: bool) -> GoalCheck {
    GoalCheck {
        state: if uncertain { "uncertain" } else { "unobserved" },
        at,
        age_seconds: age,
        changed_open: None,
        watching: 0,
        stalled: 0,
        unrouted: 0,
        paused: 0,
        waiting: 0,
        unconfirmed: 0,
        recovered: 0,
        commented: 0,
        silent: 0,
        oldest_since: None,
        moved: None,
        items: Vec::new(),
    }
}

fn activity(
    db: &Connection,
    task: &str,
    since: Option<&str>,
    fallback: Option<&str>,
) -> Result<Option<Move>> {
    let found: Option<(String, String, String, String)> = if let Some(since) = since {
        db.query_row(
            "SELECT id,thread,actor,recorded_at FROM workspace_comments
             WHERE thread=?1 AND recorded_at>=?2 AND actor!='controller'
               AND COALESCE(json_extract(source,'$.kind'),'') NOT IN ('report_notice','wait_notice','landing_review')
             ORDER BY recorded_at DESC, sequence DESC LIMIT 1",
            [task, since],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?
    } else {
        None
    };
    let found = match found {
        Some(row) => Some(row),
        None => fallback
            .map(|id| {
                db.query_row(
                    "SELECT id,thread,actor,recorded_at FROM workspace_comments
                     WHERE id=?1 AND thread=?2 AND actor!='controller'
                       AND COALESCE(json_extract(source,'$.kind'),'') NOT IN ('report_notice','wait_notice','landing_review')",
                    [id, task],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()
            })
            .transpose()?
            .flatten(),
    };
    Ok(found.map(|(id, thread, by, at)| Move { id, thread, by, at }))
}

fn hold(db: &Connection, pause: &Value) -> Result<Option<Hold>> {
    if !pause.is_object() {
        return Ok(None);
    }
    let text = |key: &str| {
        pause[key]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let question = text("question");
    let thread = question
        .as_deref()
        .map(|id| {
            db.query_row(
                "SELECT thread FROM workspace_questions WHERE id=?1",
                [id],
                |r| r.get::<_, String>(0),
            )
            .optional()
        })
        .transpose()?
        .flatten();
    let hold = Hold {
        reason: text("hold"),
        by: text("by"),
        question,
        respondent: text("respondent"),
        answer: text("answer"),
        state: text("state"),
        thread,
    };
    Ok((hold.reason.is_some()
        || hold.by.is_some()
        || hold.question.is_some()
        || hold.respondent.is_some()
        || hold.answer.is_some()
        || hold.state.is_some())
    .then_some(hold))
}

fn rows<'a>(sample: &'a Value, goal: &str) -> Vec<&'a Value> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for bucket in ["checks", "reports"] {
        for row in sample[bucket]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(_, v)| v)
        {
            if row["goal"] != goal {
                continue;
            }
            let task = row["task"].as_str().unwrap_or_default().to_owned();
            if !seen.insert(task) {
                continue;
            }
            out.push(row);
        }
    }
    out
}

pub(super) fn read_goal(
    db: &Connection,
    sample: Option<&Value>,
    goal: &str,
    observed_at: &str,
    uncertain: bool,
) -> Result<GoalCheck> {
    let Some(sample) = sample else {
        return Ok(unobserved(None, None, uncertain));
    };
    let at = sample["at"].as_str().map(str::to_owned);
    let age = at
        .as_deref()
        .and_then(|at| {
            Some(
                crate::workspace::task_time::timestamp(observed_at)?
                    - crate::workspace::task_time::timestamp(at)?,
            )
        })
        .and_then(|d| u64::try_from(d.whole_seconds()).ok());
    let stale = age.is_none_or(|a| a > generated::period() + LATE_AFTER);
    let goal_value = &sample["goals"][goal];
    if goal_value.is_null() {
        let mut check = unobserved(None, None, uncertain);
        if stale && !uncertain {
            check.state = "stale";
        }
        return Ok(check);
    }
    let Some(open) = goal_value["open"].as_object() else {
        let mut check = unobserved(at, age, uncertain);
        check.state = "uncertain";
        return Ok(check);
    };
    if !sample["checks"].is_object()
        || !sample["reports"].is_object()
        || !sample["departures"].is_object()
    {
        let mut check = unobserved(at, age, uncertain);
        check.state = "uncertain";
        return Ok(check);
    }
    let mut check = unobserved(at, age, uncertain);
    let mut covered = HashSet::new();
    let mut latest: Option<(String, String)> = None;
    for row in rows(sample, goal) {
        let task = row["task"].as_str().unwrap_or_default().to_owned();
        if !task.is_empty() && open.contains_key(&task) {
            covered.insert(task.clone());
        }
        let lead = activity(
            db,
            &task,
            row["since"].as_str(),
            row["latest_main_comment"].as_str(),
        )?;
        match row["state"].as_str().unwrap_or_default() {
            "watching" => check.watching += 1,
            "paused" => check.paused += 1,
            state => {
                check.stalled += 1;
                if state == "awaiting route" {
                    check.unrouted += 1;
                }
                if let Some(since) = row["since"].as_str()
                    && check.oldest_since.as_deref().is_none_or(|old| since < old)
                {
                    check.oldest_since = Some(since.to_owned());
                }
                if lead.is_some() {
                    check.commented += 1;
                } else {
                    check.silent += 1;
                }
            }
        }
        let paused_row = row["state"].as_str() == Some("paused");
        let watching_row = row["state"].as_str() == Some("watching");
        if !paused_row
            && !watching_row
            && let Some(found) = &lead
            && latest.as_ref().is_none_or(|(old, _)| found.at > *old)
        {
            latest = Some((found.at.clone(), found.by.clone()));
            check.moved = Some(found.clone());
        }
        let mut held = hold(db, &row["pause"])?;
        if let Some(held) = &mut held
            && held.thread.is_none()
        {
            held.thread = (!task.is_empty()).then(|| task.clone());
        }
        check.items.push(CheckItem {
            task,
            state: row["state"].as_str().unwrap_or("unknown").to_owned(),
            since: row["since"].as_str().map(str::to_owned),
            next: row["next"].as_str().map(str::to_owned),
            hold: held,
            comment: lead,
            changed: false,
        });
    }
    let waiting: HashSet<&str> = open
        .iter()
        .filter(|(_, value)| value["phase"] == "waiting")
        .map(|(task, _)| task.as_str())
        .collect();
    check.waiting = waiting.len() as u64;
    for (task, _entry) in open {
        if covered.contains(task) {
            continue;
        }
        if waiting.contains(task.as_str()) {
            check.items.push(CheckItem {
                task: task.clone(),
                state: "waiting".to_owned(),
                since: None,
                next: None,
                hold: None,
                comment: None,
                changed: false,
            });
        }
    }
    check.unconfirmed = open
        .keys()
        .filter(|task| !covered.contains(*task) && !waiting.contains(task.as_str()))
        .count() as u64;
    check.recovered = sample["departures"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, d)| {
            d["goal"] == goal
                && d["state"] == "assessed"
                && d["assessment"]["verdict"] == "accept"
                && d["assessment"]["id"]
                    .as_str()
                    .is_some_and(|id| !id.trim().is_empty())
        })
        .count() as u64;
    check.state = if uncertain {
        "uncertain"
    } else if stale {
        "stale"
    } else if check.stalled > 0 {
        "stalled"
    } else if check.unconfirmed > 0 {
        "unconfirmed"
    } else if check.watching > 0 {
        "watching"
    } else if check.paused > 0 {
        "paused"
    } else if check.waiting > 0 {
        "waiting"
    } else if check.recovered > 0 {
        "recovered"
    } else {
        "clear"
    };
    Ok(check)
}

/// Whether the sample still covers the task: its stored observation equals the one rebuilt now
/// and the sampled row's pause, when there is one, is still the current pause.
fn matches(
    db: &Connection,
    threads: &[Thread],
    questions: &[QuestionView],
    task: &crate::journal::types::Task,
    old: &Value,
    (work, facts): (&board::GoalWork, &observed::Facts),
    (sample_pause, sampled_landing): (Option<&Value>, Option<&Value>),
) -> Result<bool> {
    let now = observed::observation(task, work, threads, facts);
    if !observed::holds(old, &now, sampled_landing) {
        return Ok(false);
    }
    let Some(sample) = sample_pause else {
        return Ok(true);
    };
    let ready = task.state.phase == crate::journal::generated::Phase::Ready;
    let report = if task.state.phase == crate::journal::generated::Phase::Reported {
        task.latest_report.as_deref().unwrap_or_default()
    } else {
        ""
    };
    let current =
        premortem::pause(db, threads, questions, &task.id, report, ready)?.unwrap_or(Value::Null);
    Ok(*sample == current)
}

/// Attaches each goal's reading of the last sample. `questions` are every question read for no
/// viewer, as the sample read them; `starts` and `installed` are the snapshot's own reads.
pub(in crate::workspace) fn read(
    db: &Connection,
    journal: &Journal,
    goals: &mut [board::HomeGoal],
    (threads, questions): (&[Thread], &[QuestionView]),
    starts: HashMap<String, board::StartHold>,
    installed: Option<&str>,
) -> Result<()> {
    let sample = premortem::latest(db)?;
    let uncertain = dangling(db, premortem::DEVICE)?;
    let Some(sample) = sample else {
        for goal in goals {
            goal.check = Some(read_goal(
                db,
                None,
                &goal.mission,
                &journal.observed_at,
                uncertain,
            )?);
        }
        return Ok(());
    };
    let (work, facts) = observed::work(db, journal, (threads, questions), starts, installed)?;
    let active: HashMap<&str, &crate::journal::types::Task> = journal
        .tasks
        .iter()
        .filter(|t| !board::generated::finished(t.state.phase))
        .map(|t| (t.id.as_str(), t))
        .collect();
    let works: HashMap<&str, &board::GoalWork> = work
        .iter()
        .flat_map(|g| g.work.iter().map(|w| (w.task.as_str(), w)))
        .collect();
    // The first sampled row of each task: its pause and the queue evidence it recorded.
    let mut sampled: HashMap<&str, &Value> = HashMap::new();
    for bucket in ["checks", "reports"] {
        for row in sample[bucket]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(_, v)| v)
        {
            if let Some(task) = row["task"].as_str() {
                sampled.entry(task).or_insert(row);
            }
        }
    }
    for goal in goals {
        let mut check = read_goal(
            db,
            Some(&sample),
            &goal.mission,
            &journal.observed_at,
            uncertain,
        )?;
        if let Some(open) = sample["goals"][&goal.mission]["open"].as_object() {
            let current: Vec<&crate::journal::types::Task> = active
                .values()
                .copied()
                .filter(|t| t.mission == goal.mission)
                .collect();
            let mut matched = 0u64;
            let mut moved = HashSet::new();
            for (id, old) in open {
                let Some(task) = active.get(id.as_str()).copied() else {
                    continue;
                };
                if task.mission != goal.mission {
                    continue;
                }
                let Some(work) = works.get(id.as_str()).copied() else {
                    continue;
                };
                let row = sampled.get(id.as_str());
                let pause = row.map(|r| r.get("pause").unwrap_or(&Value::Null));
                let landing = row.and_then(|r| r.get("landing"));
                if matches(
                    db,
                    threads,
                    questions,
                    task,
                    old,
                    (work, &facts),
                    (pause, landing),
                )? {
                    matched += 1;
                } else {
                    moved.insert(id.as_str());
                }
            }
            // A sampled row whose task is current but no longer as sampled gives past advice.
            for item in &mut check.items {
                item.changed = moved.contains(item.task.as_str())
                    || (!open.contains_key(&item.task)
                        && current.iter().any(|t| t.id == item.task));
            }
            let current_open = current.len() as u64;
            if matched != current_open || matched != open.len() as u64 {
                check.changed_open = Some(current_open.saturating_sub(matched));
                if !matches!(check.state, "uncertain" | "stale") {
                    check.state = "changed";
                }
            }
        }
        goal.check = Some(check);
    }
    Ok(())
}

pub(in crate::workspace) fn reading_tag(db: &Connection) -> Result<String> {
    let now = time::OffsetDateTime::now_utc();
    let Ok(sample) = premortem::latest(db) else {
        return Ok(String::new());
    };
    let late = sample
        .as_ref()
        .and_then(|s| crate::workspace::task_time::timestamp(s["at"].as_str()?))
        .is_none_or(|at| match u64::try_from((now - at).whole_seconds()) {
            Ok(age) => age > generated::period() + LATE_AFTER,
            Err(_) => true,
        });
    Ok(format!(
        "{late}{}",
        dangling(db, premortem::DEVICE).unwrap_or(false)
    ))
}

#[cfg(test)]
#[path = "goal_check_tests.rs"]
mod tests;
