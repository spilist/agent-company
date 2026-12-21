//! The shared grounds a cron-woken member and the board use to name the next work: one row per
//! unfinished task with its candidate flag, rank, waiting time, route, goal and blocked reasons.
use super::generated;
use crate::journal::{
    Journal,
    generated::Phase,
    types::{Task, Verdict},
};
use crate::workspace::{
    Result,
    board::{Goal, GoalWork, generated::Square},
    task_time,
    types::{QuestionView, Session, Target, Thread},
};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// Who would take the work: the board asks for any member with a Company `work` grant, a
/// member's own read asks for that session, whether its grant covers main-role routes, and the
/// tasks its `work` authority covers as `take` finds it (`authority::find`).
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
    /// The session the main role is bound to, as `take` reads it.
    pub main: Option<&'a str>,
    /// Pending landings (`landing::checks::load`).
    pub landing: u64,
    /// The latest commander comment per conversation.
    pub commander: &'a HashMap<String, String>,
    pub taker: Taker<'a>,
}

/// The latest commander comment time on each conversation.
pub(crate) fn commander_spoken(tx: &rusqlite::Connection) -> Result<HashMap<String, String>> {
    let mut statement = tx.prepare(
        "SELECT thread, MAX(recorded_at) FROM workspace_comments WHERE actor='commander' GROUP BY thread",
    )?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Whether `session` holds an unrevoked Company `work` grant, which `take` needs for a main route.
pub(crate) fn company_work(tx: &rusqlite::Connection, session: &str) -> Result<bool> {
    use crate::workspace::types::{Capability, Scope};
    Ok(crate::workspace::authority::grants(tx)?.iter().any(|g| {
        g.revoked_at.is_none()
            && g.grant.session == session
            && matches!(g.grant.scope, Scope::Company)
            && g.grant.capabilities.contains(&Capability::Work)
    }))
}

/// What each `selectionRank` stands for.
const GROUNDS: [&str; 4] = ["commander", "recovery", "goal", "other"];

fn millis(at: &str) -> Option<i128> {
    task_time::timestamp(at).map(|t| t.unix_timestamp_nanos() / 1_000_000)
}

fn block(code: &str, detail: impl Into<String>) -> Value {
    json!({"code": code, "detail": detail.into()})
}

/// The route as `take` judges it (`support::company_main_pickup`): `open`, `mine`, `main`, or
/// `assigned` to another session (`unregistered` when that session is not registered). The store
/// keeps no liveness of a session, so a closed window still reads as `assigned`.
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

fn routed(route: &str, taker: Taker) -> bool {
    match route {
        "open" | "mine" => true,
        "main" => matches!(taker, Taker::Member | Taker::Session { company: true, .. }),
        _ => false,
    }
}

fn last_rejection(task: &Task) -> Option<&crate::journal::types::Assessment> {
    task.assessments
        .iter()
        .rev()
        .find(|a| a.verdict == Verdict::Reject)
}

fn phase_blocks(work: Option<&GoalWork>, task: &Task, blocked: &mut Vec<Value>) {
    if task.state.phase != Phase::Ready {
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
    // `take` routes by the task's own conversation (`threads::own_task`); a side discussion about
    // the task is used only when no own conversation exists.
    let mut thread_by_task: HashMap<&str, &Thread<C>> = HashMap::new();
    for thread in facts.threads {
        if let Target::Task { id } = &thread.target {
            let own = crate::workspace::threads::own_task(thread).is_some();
            let slot = thread_by_task.entry(id).or_insert(thread);
            if own {
                *slot = thread;
            }
        }
    }
    let mut rows = Vec::new();
    for task in &facts.journal.tasks {
        if matches!(task.state.phase, Phase::Accepted | Phase::Cancelled) {
            continue;
        }
        let id = task.id.as_str();
        let revision = task.revisions.last();
        let (goal, work) = work_by_task.get(id).copied().unzip();
        let thread = thread_by_task.get(id).copied();
        // Rejection and revision clear `latest_report`; the report history keeps every report.
        let report = task.reports.iter().max_by_key(|r| millis(&r.recorded_at));
        let rejection = last_rejection(task);
        // The commander's word counts while no later report or revision answers it.
        let answered = [
            report.and_then(|r| millis(&r.recorded_at)),
            revision.and_then(|r| millis(&r.recorded_at)),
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
        let ready = task.state.phase == Phase::Ready;
        let taken = task.current_sortie.is_some();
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
        phase_blocks(work, task, &mut blocked);
        if ready {
            if let Some(sortie) = task.current_sortie.as_deref() {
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
                        "assigned" => blocked.push(block("routed_elsewhere", back)),
                        "unregistered" => blocked.push(block("routed_unregistered", back)),
                        "main" if !routed(route, facts.taker) => {
                            blocked.push(block("routed_main", "take needs a Company work grant"));
                        }
                        _ => {}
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
            if blocked.is_empty()
                && repository == "ac"
                && generated::landing_full(facts.landing)
                && rank >= 2
            {
                blocked.push(block(
                    "landing_full",
                    format!("{} landings wait", facts.landing),
                ));
            }
        }
        let candidate = generated::seat_candidate(
            ready,
            taken,
            held,
            predecessor.is_some(),
            route.is_some_and(|r| routed(r, facts.taker)),
            incident,
            work.is_some_and(|w| !w.undecided),
        ) && blocked.is_empty();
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
            "blocked": blocked,
        }));
    }
    let key = |row: &Value| {
        (
            row["candidate"] != true,
            row["rank"].as_u64().unwrap_or(3),
            row["since"].as_str().and_then(millis).unwrap_or(i128::MAX),
            row["task"].as_str().unwrap_or("").to_owned(),
        )
    };
    rows.sort_by_cached_key(key);
    rows
}

pub(crate) fn candidates(rows: &[Value]) -> Vec<String> {
    rows.iter()
        .filter(|row| row["candidate"] == true)
        .filter_map(|row| row["task"].as_str().map(str::to_owned))
        .collect()
}

/// Why a member rests when nothing is takeable, and the open observations only main may take.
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
#[path = "selection_tests.rs"]
mod tests;
