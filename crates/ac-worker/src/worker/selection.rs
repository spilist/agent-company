use super::generated;
use crate::journal::{
    self, Expected, Journal,
    generated::Phase,
    prerequisites,
    types::{Mission, Outcome, Task, Verdict},
};
use crate::{
    Result,
    board::{Goal, GoalWork, generated::Square},
    task_time,
    types::{Capability, Comment, GrantView, QuestionView, Scope, Session, Thread},
};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy)]
pub enum Taker<'a> {
    Member,
    Session {
        id: &'a str,
        company: bool,
        work: &'a HashSet<String>,
    },
}

pub struct Facts<'a, C> {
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

pub fn commander_spoken(tx: &rusqlite::Connection) -> Result<HashMap<String, String>> {
    let mut statement = tx.prepare(
        "SELECT thread, MAX(recorded_at) FROM workspace_comments WHERE actor='commander' GROUP BY thread",
    )?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn company_work(grants: &[GrantView], session: &str) -> bool {
    grants.iter().any(|g| {
        g.revoked_at.is_none()
            && g.grant.session == session
            && matches!(g.grant.scope, Scope::Company)
            && g.grant.capabilities.contains(&Capability::Work)
    })
}

pub(crate) const GROUNDS: [&str; 4] = ["commander", "recovery", "goal", "other"];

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

pub fn recovery_basis(
    db: &rusqlite::Connection,
    task: &Task,
    worker: &str,
    report: &str,
) -> Result<Option<Expected>> {
    let eligible = match task.state.phase {
        Phase::Waiting => {
            task.latest_report.as_deref() == Some(report)
                && prerequisites::released(
                    task,
                    prerequisites::among(&prerequisites::named(db, task)?),
                )
        }
        Phase::Ready => {
            task.current_sortie.is_none()
                && task
                    .reports
                    .iter()
                    .rev()
                    .find(|r| r.outcome != Outcome::Returned)
                    .is_some_and(|r| r.id == report)
        }
        _ => false,
    };
    let target = format!("task:{}", task.id);
    if !eligible || crate::authority::find(db, worker, Some(&target), Capability::Work)?.is_none() {
        return Ok(None);
    }
    let mission: Mission = journal::store::load(
        db,
        "SELECT document FROM missions WHERE id=?1",
        &task.mission,
    )?;
    let revision = mission.current().revision;
    Ok((task.requirements().mission_revision == revision).then(|| task.basis(revision)))
}

pub fn unread(
    task: &Task,
    tasks: &[Task],
    (threads, comments): (&[&str], &[Comment]),
    viewer: &str,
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

fn phase_blocks(
    work: Option<&GoalWork>,
    task: &Task,
    ready: bool,
    questioned: bool,
    blocked: &mut Vec<Value>,
) {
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
    if work.undecided && questioned {
        blocked.push(block("question", work.standing.clone()));
    }
}

pub fn rows<C>(facts: &Facts<C>) -> Vec<Value> {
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
        .filter_map(|t| crate::threads::own_task(t).map(|id| (id, t)))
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
        let rank = crate::board::generated::selection_rank(commander, recovery, open_goal);
        let repository = work.map_or(task.repository.as_deref().unwrap_or(""), |w| {
            w.repository.as_str()
        });
        let route = thread.map(|t| route(t, facts, &registered));
        let released = work.is_some_and(|w| w.resumes_by == Some(prerequisites::By::Member));
        let ready = task.state.phase == Phase::Ready || released;
        let sortie = task.current_sortie.as_deref().filter(|_| !released);
        let allowed = route.is_some_and(|r| routed(r, facts.taker, released));
        let held = thread.is_some_and(|t| t.hold_seconds > 0);
        let predecessor = crate::board::row::live_question_id(facts.threads, facts.questions, id);
        let mut blocked = Vec::new();
        phase_blocks(
            work,
            task,
            ready,
            predecessor.is_some() || facts.questions.is_empty(),
            &mut blocked,
        );
        if ready {
            if let Some(sortie) = sortie {
                blocked.push(block("taken", sortie));
            }
            if task.reports.last().is_some_and(|r| {
                r.outcome == Outcome::Returned
                    && r.basis.revision == task.state.revision
                    && matches!(facts.taker, Taker::Session { id, .. } if r.actor == id)
            }) {
                blocked.push(block(
                    "handed_back",
                    "another member must take this handback",
                ));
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
                        blocked.push(block("predecessor", q));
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
            "expected": revision.map(|r| task.basis(r.mission_revision)),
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

pub fn candidates(rows: &[Value]) -> Vec<String> {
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

pub(crate) fn withheld(rows: &[Value], task: &str) -> String {
    let codes: Vec<&str> = rows
        .iter()
        .filter(|row| row["task"] == task)
        .flat_map(|row| row["blocked"].as_array().into_iter().flatten())
        .filter_map(|block| block["code"].as_str())
        .collect();
    codes.join(",")
}

pub fn rest(rows: &[Value]) -> Value {
    if rows.iter().any(|row| row["candidate"] == true) {
        return Value::Null;
    }
    let ungranted = rows.iter().any(|row| {
        let blocked = row["blocked"].as_array();
        blocked.is_some_and(|b| b.iter().any(|x| x["code"] == "no_work_grant"))
    });
    let reason = if ungranted {
        "no takeable work: this session lacks a work grant"
    } else {
        "no takeable work"
    };
    json!({"reason": reason})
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
