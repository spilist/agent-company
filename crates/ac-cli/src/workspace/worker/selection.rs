use super::generated;
use crate::journal::{
    GateStatus, Journal,
    generated::Phase,
    types::{Task, Verdict},
};
use crate::workspace::{
    board::{Goal, GoalWork},
    task_time,
    types::{QuestionView, Session, Target, Thread},
};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::Path;

fn task_target(target: &Target) -> Option<&str> {
    match target {
        Target::Task { id } => Some(id),
        _ => None,
    }
}

fn report_gate_blocked(task: &Task) -> bool {
    let Some(report) = task
        .latest_report
        .as_deref()
        .and_then(|id| task.reports.iter().find(|report| report.id == id))
    else {
        return false;
    };
    match &report.gate {
        Some(gate) if gate.status == GateStatus::Fail => true,
        Some(gate) if gate.status == GateStatus::NotRun => {
            report.evidence.iter().any(|e| e.reference == "ac:queue")
        }
        _ => false,
    }
}

fn goal_bottleneck(goal: &Goal, visible: &HashSet<&str>, tasks: &HashMap<&str, &Task>) -> bool {
    goal.work.iter().any(|work| {
        if !visible.contains(work.task.as_str())
            || matches!(work.phase, Phase::Accepted | Phase::Cancelled)
        {
            return false;
        }
        work.held
            || work.queued
            || work.undecided
            || work.start.is_some()
            || work.phase == Phase::Waiting
            || (work.phase == Phase::Reported
                && tasks
                    .get(work.task.as_str())
                    .is_some_and(|task| report_gate_blocked(task)))
    })
}

fn report_json(task: &Task) -> Value {
    let Some(id) = task.latest_report.as_deref() else {
        return Value::Null;
    };
    let Some(report) = task.reports.iter().find(|report| report.id == id) else {
        return Value::Null;
    };
    json!({
        "report": report.id,
        "outcome": report.outcome,
        "summary": report.summary,
        "resume_when": report.resume_when,
        "basis": report.basis,
        "recorded_at": report.recorded_at,
        "gate": report.gate.as_ref().map(|gate| json!({"status":gate.status})),
    })
}

fn rejection_json(task: &Task) -> Value {
    let Some(assessment) = task
        .assessments
        .iter()
        .rev()
        .find(|assessment| assessment.verdict == Verdict::Reject)
    else {
        return Value::Null;
    };
    json!({
        "assessment": assessment.id,
        "report": assessment.report,
        "summary": assessment.summary,
        "basis": assessment.basis,
        "recorded_at": assessment.recorded_at,
    })
}

fn block(code: &str, detail: impl Into<String>) -> Value {
    json!({"code": code, "detail": detail.into()})
}

pub(crate) fn rows<'a, C: 'a>(
    journal: &Journal,
    goals: &[Goal],
    threads: impl IntoIterator<Item = &'a Thread<C>>,
    questions: &[QuestionView],
    sessions: &[Session],
    main: Option<&str>,
    landing_full: bool,
) -> Vec<Value> {
    let registered: HashSet<&str> = sessions.iter().map(|s| s.id.as_str()).collect();
    let visible: HashSet<&str> = journal.tasks.iter().map(|t| t.id.as_str()).collect();
    let tasks: HashMap<&str, &Task> = journal
        .tasks
        .iter()
        .map(|task| (task.id.as_str(), task))
        .collect();
    let goal_bottlenecks: Vec<bool> = goals
        .iter()
        .map(|goal| goal_bottleneck(goal, &visible, &tasks))
        .collect();
    let mut work_by_task: HashMap<&str, (usize, &GoalWork)> = HashMap::new();
    for (index, goal) in goals.iter().enumerate() {
        for work in &goal.work {
            work_by_task
                .entry(work.task.as_str())
                .or_insert((index, work));
        }
    }
    let mut thread_by_task: HashMap<&str, &Thread<C>> = HashMap::new();
    for thread in threads {
        if let Some(id) = task_target(&thread.target) {
            thread_by_task.entry(id).or_insert(thread);
        }
    }
    let mut rows = Vec::new();
    for task in &journal.tasks {
        if matches!(task.state.phase, Phase::Accepted | Phase::Cancelled) {
            continue;
        }
        let id = task.id.as_str();
        let revision = task.revisions.last();
        let title = revision.map_or("", |r| r.title.as_str());
        let (goal_index, goal, work) = match work_by_task.get(id).copied() {
            Some((index, work)) => (Some(index), Some(&goals[index]), Some(work)),
            None => (None, None, None),
        };
        let bottleneck = goal_index.is_some_and(|index| goal_bottlenecks[index]);
        let report = report_json(task);
        let rejection = rejection_json(task);
        let recovery = !report.is_null() || !rejection.is_null();
        let rank = generated::selection_rank(bottleneck, recovery);
        let repository = goal.map_or(task.repository.as_deref().unwrap_or(""), |g| {
            work.map_or(g.repository.as_str(), |w| w.repository.as_str())
        });
        let thread_opt = thread_by_task.get(id).copied();
        let taken = task.current_sortie.is_some();
        let held = thread_opt.is_some_and(|thread| thread.hold_seconds > 0);
        let target = Target::Task { id: id.to_owned() };
        let predecessor = thread_opt.and_then(|thread| {
            questions.iter().find(|q| {
                q.current
                    && q.answer.is_none()
                    && (q.question.thread == thread.id
                        || q.question.affects.iter().any(|a| a == &target))
            })
        });
        let routed = match thread_opt {
            None => false,
            Some(thread) => match thread.session.as_deref() {
                None => true,
                Some(owner) => main == Some(owner) || !registered.contains(owner),
            },
        };
        let incident = crate::workspace::perf::automatic(id);
        let goal_ok = work.is_some_and(|w| !w.undecided);
        let ready = task.state.phase == Phase::Ready;
        let mut blocked = Vec::new();
        if task.state.phase != Phase::Ready {
            let detail = work.map_or_else(
                || format!("{:?}", task.state.phase),
                |w| format!("{} · {}", w.label, w.standing),
            );
            blocked.push(block("phase", detail));
        }
        if let Some(work) = work {
            if let Some(start) = &work.start {
                blocked.push(json!({
                    "code": "start_held",
                    "kind": start.kind,
                    "by": start.by,
                    "detail": start.grounds,
                    "next": start.next,
                }));
            }
            if work.held {
                blocked.push(block("held", work.standing.clone()));
            }
            if work.undecided {
                blocked.push(block("question", work.standing.clone()));
            }
            if let Some(why) = &work.why {
                blocked.push(block("resume_when", why.clone()));
            }
        }
        if ready {
            if let Some(sortie) = task.current_sortie.as_deref() {
                blocked.push(block("taken", sortie.to_owned()));
            }
            match thread_opt {
                None => blocked.push(block("no_conversation", "no task conversation")),
                Some(thread) => {
                    if thread.hold_seconds > 0 {
                        blocked.push(block(
                            "thread_held",
                            format!(
                                "thread {} held for {} seconds",
                                thread.id, thread.hold_seconds
                            ),
                        ));
                    }
                    if !routed {
                        blocked.push(block(
                            "routed_elsewhere",
                            format!(
                                "conversation is assigned to {}",
                                thread.session.as_deref().unwrap_or("another session")
                            ),
                        ));
                    }
                    if let Some(q) = predecessor {
                        blocked.push(block("predecessor", q.question.id.clone()));
                    }
                }
            }
            if work.is_none() {
                blocked.push(block("goal_missing", "task has no goal work row"));
            }
            if incident {
                blocked.push(block(
                    "automatic_incident",
                    "installation incident waits for main",
                ));
            }
            if blocked.is_empty() && landing_full && repository == "ac" && !bottleneck {
                blocked.push(block(
                    "landing_full",
                    "three landings wait and this does not resolve the blocked goal",
                ));
            }
        }
        let candidate = generated::seat_candidate(
            ready,
            taken,
            held,
            predecessor.is_some(),
            routed,
            incident,
            goal_ok,
        ) && blocked.is_empty();
        let since = work
            .and_then(|w| w.since.clone())
            .or_else(|| {
                report
                    .get("recorded_at")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .or_else(|| {
                rejection
                    .get("recorded_at")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .or_else(|| revision.map(|r| r.recorded_at.clone()));
        let remaining = work.map(|w| {
            w.conditions
                .iter()
                .filter(|c| {
                    !matches!(
                        c.square,
                        crate::workspace::board::generated::Square::Met
                            | crate::workspace::board::generated::Square::Dropped
                    )
                })
                .map(|c| json!({"text": c.text, "square": c.square}))
                .collect::<Vec<_>>()
        });
        rows.push(json!({
            "task": id,
            "title": title,
            "mission": task.mission,
            "repository": repository,
            "phase": task.state.phase,
            "candidate": candidate,
            "rank": rank,
            "ground": if bottleneck { "bottleneck" } else if recovery { "recovery" } else { "plain" },
            "since": since,
            "goal": goal.map(|g| json!({
                "mission": g.mission,
                "title": g.title,
                "repository": g.repository,
                "closed": g.closed,
                "blocked": bottleneck,
                "remaining_count": remaining.as_ref().map_or(0, Vec::len),
                "remaining": remaining,
                "standing": work.map(|w| w.standing.clone()),
                "held": work.is_some_and(|w| w.held),
                "queued": work.is_some_and(|w| w.queued),
                "undecided": work.is_some_and(|w| w.undecided),
                "why": work.and_then(|w| w.why.clone()),
                "start": work.and_then(|w| w.start.as_ref()).map(|s| json!({
                    "kind": s.kind, "by": s.by, "grounds": s.grounds, "next": s.next
                })),
            })),
            "resume": report,
            "rejection": rejection,
            "blocked": blocked,
        }));
    }
    let sort_key = |row: &Value| {
        let since = row["since"]
            .as_str()
            .and_then(task_time::timestamp)
            .map(|at| at.unix_timestamp_nanos() / 1_000_000);
        (
            row["rank"].as_u64().unwrap_or(3),
            since.unwrap_or(i128::MAX),
            row["task"].as_str().unwrap_or("").to_owned(),
        )
    };
    rows.sort_by(|a, b| {
        let (ca, cb) = (a["candidate"] == true, b["candidate"] == true);
        cb.cmp(&ca).then_with(|| sort_key(a).cmp(&sort_key(b)))
    });
    rows
}

pub(crate) fn board_rows(
    journal: &Journal,
    goals: &[Goal],
    threads: &[crate::workspace::board::ThreadView],
    questions: &[QuestionView],
    sessions: &[Session],
    main: Option<&str>,
    landing_full: bool,
) -> Vec<Value> {
    let refs: Vec<_> = threads.iter().map(|t| &t.thread).collect();
    rows(
        journal,
        goals,
        refs,
        questions,
        sessions,
        main,
        landing_full,
    )
}

pub(crate) fn snapshot_rows(
    journal: &Journal,
    goals: &[Goal],
    threads: &[crate::workspace::board::ThreadView],
    questions: &[QuestionView],
    sessions: &[Session],
    main: Option<&str>,
    landing_full: bool,
    first: bool,
) -> Vec<Value> {
    if first {
        Vec::new()
    } else {
        board_rows(
            journal,
            goals,
            threads,
            questions,
            sessions,
            main,
            landing_full,
        )
    }
}

pub(crate) fn candidates(view: &Value) -> Vec<String> {
    view["selection"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| row["candidate"] == true)
        .filter_map(|row| row["task"].as_str().map(str::to_owned))
        .collect()
}

pub(crate) fn landing_blocked(view: &Value) -> bool {
    let rows = view["selection"].as_array();
    let Some(rows) = rows else {
        return false;
    };
    !rows.iter().any(|row| row["candidate"] == true)
        && rows.iter().any(|row| {
            row["blocked"]
                .as_array()
                .is_some_and(|b| b.iter().any(|x| x["code"] == "landing_full"))
        })
}

pub(crate) fn offer_grounds(view: &Value, task: &str) -> Value {
    let Some(row) = view["selection"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["task"] == task))
    else {
        return Value::Null;
    };
    let goal = row["goal"].as_object().map(|g| {
        json!({"mission":g.get("mission"),"title":g.get("title"),
            "repository":g.get("repository"),"closed":g.get("closed"),
            "blocked":g.get("blocked"),"remaining_count":g.get("remaining_count"),
            "standing":g.get("standing"),"held":g.get("held"),"queued":g.get("queued"),
            "undecided":g.get("undecided"),"why":g.get("why"),"start":g.get("start")})
    });
    let resume = row["resume"].as_object().map(|r| {
        json!({"report":r.get("report"),"outcome":r.get("outcome"),
            "resume_when":r.get("resume_when"),"basis":r.get("basis"),
            "recorded_at":r.get("recorded_at"),"gate":r.get("gate")})
    });
    let rejection = row["rejection"].as_object().map(|r| {
        json!({"assessment":r.get("assessment"),"report":r.get("report"),
            "basis":r.get("basis"),"recorded_at":r.get("recorded_at")})
    });
    json!({"task":row["task"],"title":row["title"],"mission":row["mission"],
        "repository":row["repository"],"phase":row["phase"],"candidate":row["candidate"],
        "rank":row["rank"],"ground":row["ground"],"since":row["since"],
        "goal":goal,"resume":resume,"rejection":rejection,"blocked":row["blocked"]})
}

pub(crate) fn bottleneck(view: &Value, task: &str) -> bool {
    offer_grounds(view, task)["ground"] == "bottleneck"
}

pub(crate) fn compact_blocked(view: &Value) -> Vec<Value> {
    view["selection"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| row["candidate"] != true)
        .map(|row| {
            let goal = row["goal"].as_object().map(|g| {
                json!({"mission":g.get("mission"),"title":g.get("title"),
                    "blocked":g.get("blocked"),"remaining_count":g.get("remaining_count")})
            });
            let resume = row["resume"].as_object().map(|r| {
                json!({"report":r.get("report"),"outcome":r.get("outcome"),
                    "resume_when":r.get("resume_when"),"basis":r.get("basis"),
                    "recorded_at":r.get("recorded_at")})
            });
            json!({"task":row["task"],"title":row["title"],"rank":row["rank"],
                "blocked":row["blocked"],"goal":goal,"resume":resume})
        })
        .collect()
}

pub(crate) fn landing_blocks_start(
    store: &Path,
    task: &str,
    viewer: &str,
) -> crate::workspace::Result<bool> {
    let mut db = crate::storage::read_database(&store.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    if !super::seat::landing_full(&tx)? {
        return Ok(false);
    }
    let main = crate::workspace::lifecycle::main_session(&tx)?;
    let view =
        crate::workspace::store::seat_view_in(store, &tx, main.as_deref().unwrap_or(viewer))?;
    Ok(!bottleneck(&view, task))
}

#[cfg(test)]
#[path = "selection_tests.rs"]
mod tests;
