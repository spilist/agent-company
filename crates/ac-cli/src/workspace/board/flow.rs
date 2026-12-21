use super::super::landing;
use super::GoalWork;
use crate::journal::{GateStatus, generated::Phase, types::Report};
use crate::workspace::types::{Level, Target, View};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Clone, Debug, Serialize)]
pub struct Flow {
    pub summary: String,
    pub queue: String,
    pub seat: String,
    pub machines: Vec<String>,
    pub alerts: Vec<String>,
    pub requests: Vec<String>,
    pub requests_more: u64,
    pub tasks: Vec<String>,
}

fn short(s: &str) -> String {
    let mut chars = s.chars().map(|c| if c.is_control() { ' ' } else { c });
    let mut line: String = chars.by_ref().take(120).collect();
    if chars.next().is_some() {
        line.push('…');
    }
    line
}

fn handoff_fault(w: &GoalWork, report: Option<&Report>) -> Option<&'static str> {
    if w.phase != Phase::Reported || w.repository != "ac" {
        return None;
    }
    let r = report.filter(|r| r.commit.is_some())?;
    if !r.evidence.iter().any(|e| e.reference == "ac:queue") {
        return Some("missing ac:queue");
    }
    let mode = landing::serial::queue_mode(
        r.evidence
            .iter()
            .map(|e| (Some(e.reference.as_str()), Some(e.observation.as_str()))),
    );
    let passed = r
        .gate
        .as_ref()
        .is_some_and(|g| g.status == GateStatus::Pass);
    (passed && !landing::generated::serial_entry(true, mode.is_some(), &mode))
        .then_some("invalid ac:queue row")
}

fn missing_handoff(w: &GoalWork, report: Option<&Report>) -> bool {
    handoff_fault(w, report).is_some()
}

fn reason(
    w: &GoalWork,
    report: Option<&Report>,
    waiting_why: Option<&str>,
    exhausted: Option<&str>,
) -> String {
    if let Some(hold) = &w.start {
        return format!("{} · {}", hold.by, short(&hold.grounds));
    }
    if w.phase == Phase::Waiting {
        return short(waiting_why.unwrap_or(&w.standing));
    }
    if let Some(reason) = exhausted {
        return short(reason);
    }
    if let Some(fault) = handoff_fault(w, report) {
        return format!("outside queue · {fault} · {}", short(&w.standing));
    }
    short(&w.standing)
}

pub(in crate::workspace) fn attach_to_whole_view(mut view: View, unscoped: bool) -> View {
    if unscoped && view.task.is_none() {
        view.home.flow = Some(project(&view));
    }
    view
}

pub(in crate::workspace) fn project(view: &View) -> Flow {
    let records: HashMap<_, _> = view
        .journal
        .tasks
        .iter()
        .map(|t| (t.id.as_str(), t))
        .collect();
    let (mut ready, mut waiting, mut reported) = (0, 0, 0);
    let mut unmapped = Vec::new();
    let mut tasks = Vec::new();
    let mut queue = Vec::new();
    let mut active = Vec::new();
    let mut warnings = Vec::new();
    let notices: HashMap<_, _> = view
        .comments
        .iter()
        .filter(|c| {
            c.source_kind == "wait_notice"
                && (c.id.starts_with("worker-limit-") || c.id.starts_with("worker-idle-"))
        })
        .map(|c| (c.thread.as_str(), c))
        .collect();
    let mut linux = 0;
    let mut urgent = Vec::new();
    let mut outside = 0;
    let holds: HashMap<_, _> = view
        .idle_offer
        .held
        .iter()
        .map(|h| (h.task.as_str(), h))
        .collect();
    let waits: HashMap<_, _> = view
        .waiting
        .iter()
        .filter_map(|wait| match wait {
            super::Wait::Work {
                task, session, why, ..
            } => Some((task.as_str(), (session, why))),
            super::Wait::Needs { .. } => None,
        })
        .collect();
    let mut assignments = Vec::new();
    let age = |at: &str| {
        crate::workspace::board_time::waited(
            &at.into(),
            &view.idle_offer.observed_at.as_str().into(),
        )
    };
    for w in view.goals.iter().flat_map(|g| &g.work) {
        match w.phase {
            Phase::Ready => {
                ready += 1;
                if let Some(task) = records.get(w.task.as_str()) {
                    let rev = task.requirements();
                    if crate::workspace::worker::seat_policy::requires_linux(
                        &serde_json::json!({"title":rev.title,"requirements":rev.requirements}),
                    ) {
                        linux += 1;
                    }
                }
            }
            Phase::Waiting => waiting += 1,
            Phase::Reported => reported += 1,
            Phase::Running => {
                let owner = records
                    .get(w.task.as_str())
                    .and_then(|t| {
                        t.sorties
                            .iter()
                            .find(|s| Some(&s.id) == t.current_sortie.as_ref())
                    })
                    .map_or("unknown owner", |s| &s.owner);
                let assigned = format!(
                    "{} · {} · assigned {}",
                    short(&w.title),
                    owner,
                    age(w.since.as_deref().unwrap_or(""))
                );
                if !view.seat.machines.iter().any(|m| m.assigned(&w.task)) {
                    unmapped.push(format!(
                        "{assigned} · assignment without machine record · check worker"
                    ));
                }
                if let Some(r) = view.delivery.receivers.iter().find(|r| {
                    r.session == owner && w.since.as_ref().is_some_and(|at| &r.observed_at >= at)
                }) {
                    use crate::workspace::delivery::generated::Receiver;
                    let observation = format!(
                        "{assigned} · last receiver check {} ago · {}",
                        age(&r.observed_at),
                        short(&r.label)
                    );
                    if matches!(
                        r.receiver,
                        Receiver::Unmatched | Receiver::Unanswered | Receiver::Ambiguous
                    ) {
                        warnings.push(observation);
                    } else {
                        assignments.push(observation);
                    }
                } else if view.seat.machines.iter().any(|m| m.assigned(&w.task)) {
                    assignments.push(format!("{assigned} · no receiver check since pickup"));
                }
                if let Some(at) = w.since.as_deref()
                    && let Some(c) = notices.get(w.task.as_str())
                    && c.recorded_at.as_str() >= at
                {
                    let event = c
                        .body
                        .strip_prefix(&format!("Task {} worker ", w.task))
                        .unwrap_or(&c.body);
                    warnings.push(format!(
                        "{} · last notice {} ago · {}",
                        short(&w.title),
                        age(&c.recorded_at),
                        short(event)
                    ));
                }
                continue;
            }
            _ => continue,
        }
        let report = records.get(w.task.as_str()).and_then(|t| {
            t.reports
                .iter()
                .find(|r| Some(&r.id) == t.latest_report.as_ref())
        });
        let held = holds
            .get(w.task.as_str())
            .filter(|_| w.phase == Phase::Ready);
        outside += usize::from(missing_handoff(w, report));
        let row = waits.get(w.task.as_str()).copied();
        let main = |who: &str| -> String {
            if view.main_brief.main_session.as_deref() == Some(who) {
                "main".into()
            } else {
                who.into()
            }
        };
        let exhausted =
            (w.phase == Phase::Ready && held.is_none() && !w.undecided && w.start.is_none())
                .then(|| view.seat.exhausted.get(w.task.as_str()).map(String::as_str))
                .flatten();
        let owner = if w.undecided {
            "decision pending".into()
        } else if w.phase == Phase::Waiting {
            row.and_then(|(session, _)| session.as_deref())
                .unwrap_or("Unassigned")
                .into()
        } else if w.phase == Phase::Ready {
            held.map_or(
                if exhausted.is_some() {
                    "unassigned"
                } else {
                    "unassigned · see auto check"
                },
                |h| h.by.as_str(),
            )
            .into()
        } else if let Some(who) = row.and_then(|(session, _)| session.as_deref()) {
            main(who)
        } else {
            format!(
                "no eligible reviewer · {} designated, cannot assess",
                main(&w.judge)
            )
        };
        let waiting_why = row
            .filter(|_| w.phase == Phase::Waiting)
            .and_then(|(_, why)| why.as_deref());
        let line = format!(
            "{} · {} · {} · {} · {}",
            w.label,
            short(&w.title),
            owner,
            held.map_or_else(
                || reason(w, report, waiting_why, exhausted),
                |h| short(&h.grounds)
            ),
            age(if w.queued || w.standing.starts_with("Queue blocked ·") {
                report.map_or("", |r| r.recorded_at.as_str())
            } else {
                w.since.as_deref().unwrap_or("")
            })
        );
        if w.standing.starts_with("Queue blocked ·") {
            warnings.push(line);
        } else if w.queue_active {
            active.push((w.queue_publishing, line));
        } else if w.queued
            && let Some(r) = report
        {
            queue.push((&r.recorded_at, &r.id, line));
        } else if w.phase == Phase::Waiting
            || w.start.is_some()
            || missing_handoff(w, report)
            || w.held
        {
            urgent.push((w.phase != Phase::Waiting, &w.since, line));
        } else {
            tasks.push(line);
        }
    }
    urgent.sort_unstable();
    if !urgent.is_empty() {
        warnings.insert(0, urgent.remove(0).2);
    }
    let mut tasks: Vec<_> = urgent
        .into_iter()
        .map(|(_, _, line)| line)
        .chain(tasks)
        .collect();
    queue.sort_unstable();
    let publishing_count = active.iter().filter(|(publishing, _)| *publishing).count();
    let mut head = if publishing_count == 1 || (publishing_count == 0 && active.len() == 1) {
        let index = active
            .iter()
            .position(|(publishing, _)| *publishing)
            .unwrap_or(0);
        let (publishing, line) = active.remove(index);
        tasks.extend(active.into_iter().map(|(_, line)| line));
        format!(
            "Queue active{} · {} since report",
            if publishing { " · publishing" } else { "" },
            line
        )
    } else if active.is_empty() {
        if queue.is_empty() {
            "Queue · no pending report shown".into()
        } else {
            format!("Queue · {} pending", queue.len())
        }
    } else {
        warnings.extend(
            active
                .into_iter()
                .map(|(_, line)| format!("Multiple active queue records · {line}")),
        );
        "Queue · multiple active records · check queue".into()
    };
    tasks.extend(queue.into_iter().map(|(_, _, line)| line));
    if let Some(red) = view
        .conditions
        .iter()
        .find(|c| c.subject == "red main" && c.level == Level::Attention && !c.stale)
    {
        head.push_str(&format!(
            " · red main · {} · frozen for {}",
            short(&red.summary),
            age(&red.since)
        ));
    }
    let machines = view
        .seat
        .machines
        .iter()
        .map(|m| m.activity(linux, unmapped.is_empty()))
        .collect();
    if !unmapped.is_empty() {
        warnings.push(unmapped.remove(0));
        tasks.extend(unmapped);
    }
    warnings.extend(
        view.conditions
            .iter()
            .filter(|c| {
                c.level != Level::Ok
                    && ((c.subject == "red main" && (c.level != Level::Attention || c.stale))
                        || c.subject.contains("worker")
                        || c.subject.starts_with("Worker ")
                        || c.subject == "Integration PR lifecycle")
            })
            .map(|c| {
                format!(
                    "{} · {} · {} · {}",
                    short(&c.subject),
                    c.level.name(),
                    short(&c.summary),
                    age(&c.since)
                )
            }),
    );
    let latest: HashMap<&str, &str> = view
        .comments
        .iter()
        .filter(|c| c.actor == "commander")
        .map(|c| {
            let edited = c.amended.as_ref().map_or("", |a| a.at.as_str());
            (c.thread.as_str(), c.recorded_at.as_str().max(edited))
        })
        .fold(HashMap::new(), |mut latest, (thread, at)| {
            latest
                .entry(thread)
                .and_modify(|seen: &mut &str| *seen = (*seen).max(at))
                .or_insert(at);
            latest
        });
    let requests: Vec<_> =
        view.threads
            .iter()
            .filter(|t| {
                !t.finished
                    && !matches!(t.thread.target, Target::Task { .. })
                    && !view.questions.iter().any(|q| {
                        q.current && q.answer.is_none() && q.question.thread == t.thread.id
                    })
            })
            .filter(|t| {
                latest.get(t.thread.id.as_str()).is_some_and(|at| {
                    t.derived
                        .iter()
                        .all(|d| d.interpretation.at.as_deref().is_none_or(|made| made < *at))
                })
            })
            .map(|t| t.thread.id.clone())
            .collect();
    let last = view.seat.reason.as_deref().unwrap_or("no tick recorded");
    let explanation = match last.split_whitespace().next() {
        Some("landing") => "unlanded reports at capacity · ",
        Some("exhausted") => "restart limit reached · ",
        Some("slots_full") => "no free slots · ",
        Some("no_work") => "no ready tasks · ",
        _ => "",
    };
    tasks.extend(assignments);
    let handoffs = if outside == 0 {
        String::new()
    } else {
        format!(" · {outside} outside queue without handoff")
    };
    let count = requests.len();
    let requests: Vec<_> = requests.into_iter().rev().take(12).collect();
    let requests_more = (count - requests.len()) as u64;
    Flow {
        summary: format!(
            "{ready} ready · {waiting} waiting · {reported} reported{handoffs} · Commander threads to check {count}"
        ),
        queue: head,
        seat: format!(
            "Auto {} · last check {explanation}{}",
            if view.seat.enabled { "on" } else { "off" },
            short(last)
        ),
        machines,
        alerts: warnings,
        requests,
        requests_more,
        tasks,
    }
}
