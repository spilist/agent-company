use super::generated;
use crate::journal::{
    Journal,
    generated::Phase,
    prerequisites,
    types::{Task, Verdict},
};
use crate::workspace::{
    Result,
    board::{Goal, GoalWork, generated::Square},
    lifecycle::Mains,
    task_time,
    types::{Capability, Comment, GrantView, QuestionView, Scope, Session, Target, Thread},
};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy)]
pub(crate) enum Taker<'a> {
    Member,
    Session {
        id: &'a str,
        company: bool,
        work: &'a HashSet<String>,
    },
}

pub(crate) struct Facts<'a, C> {
    pub journal: &'a Journal,
    pub goals: &'a [Goal],
    pub threads: &'a [Thread<C>],
    pub questions: &'a [QuestionView],
    pub sessions: &'a [Session],
    pub main: Option<&'a str>,
    pub landing: u64,
    pub commander: &'a HashMap<String, String>,
    pub taker: Taker<'a>,
}

pub(crate) fn commander_spoken(tx: &rusqlite::Connection) -> Result<HashMap<String, String>> {
    let mut statement = tx.prepare(
        "SELECT thread, MAX(recorded_at) FROM workspace_comments WHERE actor='commander' GROUP BY thread",
    )?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn company_work(grants: &[GrantView], session: &str) -> bool {
    grants.iter().any(|g| {
        g.revoked_at.is_none()
            && g.grant.session == session
            && matches!(g.grant.scope, Scope::Company)
            && g.grant.capabilities.contains(&Capability::Work)
    })
}

pub(in crate::workspace) const GROUNDS: [&str; 4] = ["commander", "recovery", "goal", "other"];

fn millis(at: &str) -> Option<i128> {
    task_time::timestamp(at).map(|t| t.unix_timestamp_nanos() / 1_000_000)
}

fn block(code: &str, detail: impl Into<String>) -> Value {
    json!({"code": code, "detail": detail.into()})
}

fn route<C>(thread: &Thread<C>, facts: &Facts<C>, registered: &HashSet<&str>) -> &'static str {
    let Some(owner) = thread.session.as_deref() else {
        return "open";
    };
    if matches!(facts.taker, Taker::Session { id, .. } if id == owner) {
        "mine"
    } else if thread.route_role.as_deref() == Some("main") && facts.main == Some(owner) {
        "main"
    } else if registered.contains(owner) {
        "assigned"
    } else {
        "unregistered"
    }
}

fn routed(route: &str, taker: Taker, released: bool) -> bool {
    let company = matches!(taker, Taker::Member | Taker::Session { company: true, .. });
    match route {
        "mine" => true,
        _ if released => company,
        "open" => true,
        "main" => company,
        _ => false,
    }
}

pub(crate) fn unread(
    task: &Task,
    tasks: &[Task],
    (threads, comments): (&[&str], &[Comment]),
    (viewer, main): (&str, Option<&str>),
) -> Vec<String> {
    if !prerequisites::message_continues(task, prerequisites::among(tasks)) {
        return Vec::new();
    }
    let taken = task
        .sorties
        .iter()
        .find(|s| task.current_sortie.as_ref() == Some(&s.id))
        .and_then(|s| millis(&s.recorded_at));
    comments
        .iter()
        .filter(|c| {
            let amended = c.amended.as_ref().and_then(|a| millis(&a.at));
            threads.contains(&c.thread.as_str())
                && c.actor != viewer
                && (c.actor == "commander" || c.main_at_write || Some(c.actor.as_str()) == main)
                && millis(&c.recorded_at).max(amended) > taken
                && !c.acknowledged_by.iter().any(|reader| reader == viewer)
        })
        .map(|c| c.amended.as_ref().map_or(&c.id, |a| &a.id).clone())
        .collect()
}

fn last_rejection(task: &Task) -> Option<&crate::journal::types::Assessment> {
    task.assessments
        .iter()
        .rev()
        .find(|a| a.verdict == Verdict::Reject)
}

fn phase_blocks(work: Option<&GoalWork>, task: &Task, ready: bool, blocked: &mut Vec<Value>) {
    if !ready {
        let detail = work.map_or_else(
            || format!("{:?}", task.state.phase),
            |w| format!("{} · {}", w.label, w.standing),
        );
        blocked.push(block("phase", detail));
    }
    let Some(work) = work else {
        return;
    };
    if let Some(start) = &work.start {
        blocked.push(block(
            "start_held",
            format!("{}: {}", start.kind, start.grounds),
        ));
    }
    if work.held {
        blocked.push(block("held", work.standing.clone()));
    }
    if work.undecided {
        blocked.push(block("question", work.standing.clone()));
    }
}

pub(crate) fn rows<C>(facts: &Facts<C>) -> Vec<Value> {
    let registered: HashSet<&str> = facts.sessions.iter().map(|s| s.id.as_str()).collect();
    let mut work_by_task: HashMap<&str, (&Goal, &GoalWork)> = HashMap::new();
    for goal in facts.goals {
        for work in &goal.work {
            work_by_task
                .entry(work.task.as_str())
                .or_insert((goal, work));
        }
    }
    let thread_by_task: HashMap<&str, &Thread<C>> = facts
        .threads
        .iter()
        .filter_map(|t| crate::workspace::threads::own_task(t).map(|id| (id, t)))
        .collect();
    let mut rows = Vec::new();
    for task in &facts.journal.tasks {
        if matches!(task.state.phase, Phase::Accepted | Phase::Cancelled) {
            continue;
        }
        let id = task.id.as_str();
        let revision = task.revisions.last();
        let (goal, work) = work_by_task.get(id).copied().unzip();
        let thread = thread_by_task.get(id).copied();
        let report = task.reports.iter().max_by_key(|r| millis(&r.recorded_at));
        let rejection = last_rejection(task);
        let changed = task
            .revisions
            .iter()
            .rev()
            .take_while(|r| task.unchanged_since(r.revision))
            .last();
        let answered = [
            report.and_then(|r| millis(&r.recorded_at)),
            changed.and_then(|r| millis(&r.recorded_at)),
        ]
        .into_iter()
        .flatten()
        .max();
        let commander = thread
            .and_then(|t| facts.commander.get(&t.id))
            .and_then(|at| millis(at))
            .is_some_and(|spoken| answered.is_none_or(|answered| spoken > answered));
        let recovery = report.is_some() || rejection.is_some();
        let open_goal = goal.is_some_and(|g| !g.closed);
        let rank =
            crate::workspace::board::generated::selection_rank(commander, recovery, open_goal);
        let repository = work.map_or(task.repository.as_deref().unwrap_or(""), |w| {
            w.repository.as_str()
        });
        let route = thread.map(|t| route(t, facts, &registered));
        let released = work.is_some_and(|w| w.resumes_by == Some(prerequisites::By::Member));
        let ready = task.state.phase == Phase::Ready || released;
        let sortie = task.current_sortie.as_deref().filter(|_| !released);
        let allowed = route.is_some_and(|r| routed(r, facts.taker, released));
        let held = thread.is_some_and(|t| t.hold_seconds > 0);
        let predecessor = thread.and_then(|thread| {
            let target = Target::Task { id: id.to_owned() };
            facts.questions.iter().find(|q| {
                q.current
                    && q.answer.is_none()
                    && (q.question.thread == thread.id || q.question.affects.contains(&target))
            })
        });
        let incident = crate::workspace::perf::automatic(id);
        let mut blocked = Vec::new();
        phase_blocks(work, task, ready, &mut blocked);
        if ready {
            if let Some(sortie) = sortie {
                blocked.push(block("taken", sortie));
            }
            match (thread, route) {
                (Some(thread), Some(route)) => {
                    if held {
                        blocked.push(block("thread_held", format!("{} s", thread.hold_seconds)));
                    }
                    let owner = thread.session.as_deref().unwrap_or("");
                    let back = format!("{owner}; main can return_thread");
                    match route {
                        _ if allowed => {}
                        "assigned" => blocked.push(block("routed_elsewhere", back)),
                        "unregistered" => blocked.push(block("routed_unregistered", back)),
                        _ => blocked.push(block(
                            format!("routed_{route}").as_str(),
                            "take needs a Company work grant",
                        )),
                    }
                    if let Some(q) = predecessor {
                        blocked.push(block("predecessor", q.question.id.clone()));
                    }
                }
                _ => blocked.push(block("no_conversation", "no task conversation")),
            }
            if work.is_none() {
                blocked.push(block("goal_missing", "task has no goal work row"));
            }
            if let Taker::Session { work: granted, .. } = facts.taker
                && !granted.contains(id)
            {
                blocked.push(block(
                    "no_work_grant",
                    "take needs work authority on this task",
                ));
            }
            if incident {
                blocked.push(block(
                    "automatic_incident",
                    "installation incident waits for main",
                ));
            }
        }
        let candidate = blocked.is_empty();
        let last =
            candidate && rank >= 2 && repository == "ac" && generated::landing_full(facts.landing);
        let since = [
            revision.map(|r| r.recorded_at.as_str()),
            rejection.map(|a| a.recorded_at.as_str()),
        ]
        .into_iter()
        .flatten()
        .max_by_key(|at| millis(at));
        let remaining = work.map(|w| {
            w.conditions
                .iter()
                .filter(|c| !matches!(c.square, Square::Met | Square::Dropped))
                .count()
        });
        rows.push(json!({
            "task": id,
            "title": revision.map_or("", |r| r.title.as_str()),
            "repository": repository,
            "phase": task.state.phase,
            "candidate": candidate,
            "rank": rank,
            "ground": GROUNDS[rank.min(3) as usize],
            "since": since,
            "route": route,
            "goal": goal.map(|g| json!({"mission": g.mission, "title": g.title, "remaining": remaining})),
            "report": report.map(|r| r.id.as_str()),
            "rejection": rejection.map(|a| a.id.as_str()),
            "last": last.then(|| format!("{} landings wait", facts.landing)),
            "blocked": blocked,
        }));
    }
    let key = |row: &Value| {
        (
            row["candidate"] != true,
            row["last"].is_string(),
            row["rank"].as_u64().unwrap_or(3),
            row["since"].as_str().and_then(millis).unwrap_or(i128::MAX),
            row["task"].as_str().unwrap_or("").to_owned(),
        )
    };
    rows.sort_by_cached_key(key);
    rows
}

/// The reports `viewer` may judge now, oldest first. It is kept apart from `rows` so that no
/// reader of takeable work can mistake a report for a task to take. `basis` names the report and
/// the latest correction of it, so a wake offers a corrected report again.
pub(crate) fn assessments<C>(
    (journal, goals, mains): (&Journal, &[Goal], &Mains),
    (threads, comments): (&[Thread<C>], &[Comment]),
    (viewer, granted): (&str, &HashSet<&str>),
) -> Vec<Value> {
    let works: HashMap<&str, &GoalWork> = goals
        .iter()
        .flat_map(|g| &g.work)
        .map(|w| (w.task.as_str(), w))
        .collect();
    let mut found = Vec::new();
    for task in &journal.tasks {
        let Some(report) = task
            .reports
            .iter()
            .find(|r| Some(&r.id) == task.latest_report.as_ref())
        else {
            continue;
        };
        let Some(work) = works.get(task.id.as_str()) else {
            continue;
        };
        let thread = threads
            .iter()
            .find(|t| crate::workspace::threads::own_task(t) == Some(task.id.as_str()));
        if thread.is_some_and(|t| t.hold_seconds > 0)
            || !generated::cron_judge(
                work.assessing(Some(viewer)) && mains.may_judge(viewer, task),
                granted.contains(task.id.as_str()),
                report.actor == viewer,
            )
        {
            continue;
        }
        let delivered = millis(&report.recorded_at);
        let key = report.id.strip_prefix("ws-").unwrap_or(&report.id);
        let corrected = comments
            .iter()
            .filter(|c| thread.is_some_and(|t| t.id == c.thread))
            .filter_map(|c| {
                let amended = c.amended.as_ref();
                let at = millis(amended.map_or(&c.recorded_at, |a| &a.at));
                let directs = c.actor == "commander" || c.main_at_write;
                ((c.id == key && amended.is_some()) || (directs && at > delivered))
                    .then(|| (at, amended.map_or(&c.id, |a| &a.id).as_str()))
            })
            .max()
            .map_or("", |(_, id)| id);
        found.push((
            delivered,
            json!({"task": task.id, "report": report.id,
                "basis": format!("{} {corrected}", report.id)}),
        ));
    }
    found.sort_by_key(|(at, row)| (*at, row["task"].as_str().map(str::to_owned)));
    found.into_iter().map(|(_, row)| row).collect()
}

pub(crate) fn candidates(rows: &[Value]) -> Vec<String> {
    rows.iter()
        .filter(|row| row["candidate"] == true)
        .filter_map(|row| row["task"].as_str().map(str::to_owned))
        .collect()
}

pub(crate) fn first(rows: &[Value]) -> Option<&str> {
    rows.first()
        .filter(|row| row["candidate"] == true)
        .and_then(|row| row["task"].as_str())
}

pub(crate) fn offers(rows: &[Value], task: &str) -> bool {
    rows.iter()
        .any(|row| row["candidate"] == true && row["task"] == task)
}

pub(crate) fn withheld(rows: &[Value], task: &str) -> (bool, String) {
    let codes: Vec<&str> = rows
        .iter()
        .filter(|row| row["task"] == task)
        .flat_map(|row| row["blocked"].as_array().into_iter().flatten())
        .filter_map(|block| block["code"].as_str())
        .collect();
    let reserved = !codes.is_empty()
        && codes
            .iter()
            .all(|code| matches!(*code, "routed_elsewhere" | "automatic_incident"));
    (reserved, codes.join(","))
}

pub(crate) fn rest(rows: &[Value]) -> Value {
    if rows.iter().any(|row| row["candidate"] == true) {
        return Value::Null;
    }
    let main_only: Vec<&Value> = rows
        .iter()
        .filter(|row| {
            row["blocked"]
                .as_array()
                .is_some_and(|b| b.iter().any(|x| x["code"] == "automatic_incident"))
        })
        .map(|row| &row["task"])
        .collect();
    json!({"reason": "no takeable work", "main_only": main_only})
}

#[cfg(test)]
pub(crate) fn member_rows(
    journal: &Journal,
    goals: &[Goal],
    threads: &[Thread<()>],
    commander: &[(&str, &str)],
) -> Vec<Value> {
    rows(&Facts {
        journal,
        goals,
        threads,
        questions: &[],
        sessions: &[],
        main: None,
        landing: 0,
        commander: &commander
            .iter()
            .map(|(thread, at)| ((*thread).to_owned(), (*at).to_owned()))
            .collect(),
        taker: Taker::Member,
    })
}

#[cfg(test)]
#[path = "selection_tests.rs"]
pub(super) mod tests;
