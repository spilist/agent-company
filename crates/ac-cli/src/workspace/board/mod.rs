pub(super) mod generated;
mod waiting;
pub(super) use waiting::queue_steps;
pub use waiting::{Wait, pulse, waiting};
mod view;
pub use view::*;

use super::repositories::{Shown, generated as repository, placement};
use super::{Result, delivery, types::*, wiki::Wiki};
use crate::journal::Journal;
use generated::Asking;
use rusqlite::Connection;
use serde_json::Value;
use std::collections::HashMap;

/// The area that holds the standing checks of the legacy runtime: its evidence in the home
/// repository's `docs/Areas.yaml` names them as the conditions of the company's work.
const READINGS_AREA: &str = "company";

/// The numbered lines of a task's requirements; a task with none is one condition, its title.
pub(super) fn conditions_of(title: &str, requirements: &str) -> Vec<String> {
    let mut found: Vec<String> = vec![];
    for line in requirements.lines() {
        if let Some(condition) = crate::journal::numbered_condition(line) {
            found.push(condition.to_owned());
        } else if let Some(last) = found.last_mut()
            && !line.trim().is_empty()
        {
            last.push(' ');
            last.push_str(line.trim());
        }
    }
    if found.is_empty() {
        found.push(title.to_owned());
    }
    found
}

/// The whiteboards of level 0 in the order they are drawn: the goals with work still open, the
/// areas, the board of everything else, then the finished goals. Each conversation is on exactly
/// one board, its goal's or the one of everything else.
pub fn boards(
    journal: &Journal,
    threads: &[ThreadView],
    goals: &[Goal],
    readings: &[Condition],
    repositories: &[Shown],
    retro_threads: &[String],
) -> Boards {
    let works = works(journal);
    let missions: Vec<String> = journal.missions.iter().map(|m| m.id.clone()).collect();
    let goal_of =
        |view: &ThreadView| generated::goal_of(&object(&view.thread.target), &missions, &works);
    let claims: Vec<_> = goals
        .iter()
        .filter_map(|goal| {
            let area = goal.area.as_ref()?;
            let repo = repositories
                .iter()
                .find(|r| r.record.slug == goal.repository)?;
            repo.areas.iter().any(|a| a.id == area.id).then(|| {
                (
                    goal.mission.clone(),
                    repository::area_key(&goal.repository, &area.id),
                )
            })
        })
        .collect();
    let goal_boards = |closed: bool| -> Vec<Whiteboard> {
        goals
            .iter()
            .filter(|goal| goal.closed == closed)
            .map(|goal| Whiteboard {
                key: format!("mission:{}", goal.mission),
                kind: "goal",
                repository: Some(goal.repository.clone()),
                title: goal.title.clone(),
                threads: threads
                    .iter()
                    .filter(|t| generated::board_of(&goal_of(t)).as_deref() == Some(&goal.mission))
                    .map(|t| t.thread.id.clone())
                    .collect(),
                goals: vec![],
                readings: vec![],
            })
            .collect()
    };
    let mut list = goal_boards(false);
    for shown in repositories {
        let slug = &shown.record.slug;
        for area in &shown.areas {
            let id = &area.id;
            let key = repository::area_key(slug, id);
            let owned = |goal: &&Goal| {
                generated::area_of(&Some(goal.mission.clone()), &claims).as_ref() == Some(&key)
            };
            list.push(Whiteboard {
                key: key.clone(),
                kind: "area",
                repository: Some(slug.clone()),
                title: area.name.clone(),
                threads: vec![],
                goals: goals
                    .iter()
                    .filter(owned)
                    .map(|g| g.mission.clone())
                    .collect(),
                readings: if id == READINGS_AREA && *slug == repository::home() {
                    readings.iter().map(|r| r.subject.clone()).collect()
                } else {
                    vec![]
                },
            });
        }
    }
    list.push(Whiteboard {
        key: "other".into(),
        kind: "other",
        repository: None,
        title: "Everything else".into(),
        threads: threads
            .iter()
            .filter(|t| generated::board_of(&goal_of(t)).is_none())
            .map(|t| t.thread.id.clone())
            .collect(),
        goals: vec![],
        readings: vec![],
    });
    list.extend(goal_boards(true));
    // The boldest retro post-it is drawn first on its board.
    for board in &mut list {
        board.threads.sort_by_key(|id| {
            retro_threads
                .iter()
                .position(|retro| retro == id)
                .unwrap_or(usize::MAX)
        });
    }
    let no_area = NoArea {
        goals: goals
            .iter()
            .filter(|g| generated::area_of(&Some(g.mission.clone()), &claims).is_none())
            .count() as u64,
        threads: threads
            .iter()
            .filter(|t| generated::area_of(&goal_of(t), &claims).is_none())
            .count() as u64,
    };
    Boards { list, no_area }
}

/// Reads each distinct time once for a snapshot.
struct Times<'a> {
    db: &'a Connection,
    read: HashMap<String, Option<u64>>,
}

impl Times<'_> {
    fn millis(&mut self, time: &str) -> Result<Option<u64>> {
        if let Some(known) = self.read.get(time) {
            return Ok(*known);
        }
        let value: Option<i64> = self.db.query_row(
            "SELECT CAST(ROUND((julianday(?1)-2440587.5)*86400000.0) AS INTEGER)",
            [time],
            |row| row.get(0),
        )?;
        let value = value.and_then(|value| u64::try_from(value).ok());
        self.read.insert(time.to_owned(), value);
        Ok(value)
    }
}

fn object(target: &Target) -> Option<String> {
    match target {
        Target::Task { id } | Target::Mission { id } => Some(id.clone()),
        Target::Session { .. } | Target::Main | Target::Document { .. } => None,
    }
}

fn interpretation(
    times: &mut Times,
    thread: &Thread,
    sources: &Sources,
    (interpretations, journal): (&[(String, String)], &[generated::Work]),
) -> Result<Option<Interpretation>> {
    let Some(frame) = sources.frames.iter().rev().find(|f| f.thread == thread.id) else {
        return Ok(None);
    };
    let links: Vec<String> = frame.links.iter().filter_map(object).collect();
    let objects = generated::concerned(
        &generated::named(&thread.id, &object(&thread.target), &links, interpretations),
        journal,
    );
    let mut entries = vec![];
    for entry in &sources.journal.entries {
        if objects.contains(&entry.receipt.object) {
            entries.push(times.millis(&entry.receipt.recorded_at)?);
        }
    }
    Ok(Some(Interpretation {
        frame: frame.id.clone(),
        current: generated::frame_current(
            frame.basis == thread.basis,
            times.millis(&frame.recorded_at)?,
            &entries,
        ),
    }))
}

pub struct Sources<'a> {
    pub goals: &'a [Goal],
    pub actor: Option<&'a str>,
    pub journal: &'a Journal,
    pub frames: &'a [Frame],
    pub interpretations: &'a [Value],
    pub questions: &'a [QuestionView],
    pub comments: &'a [Comment],
    pub wiki: &'a Wiki,
    pub delivery: &'a delivery::Projection,
}

pub fn threads(
    db: &Connection,
    threads: Vec<Thread>,
    sources: &Sources,
) -> Result<Vec<ThreadView>> {
    let mut times = Times {
        db,
        read: HashMap::new(),
    };
    let interpretations: Vec<(String, String)> = sources
        .interpretations
        .iter()
        .filter_map(|i| Some((i["thread"].as_str()?.into(), i["object"].as_str()?.into())))
        .collect();
    let by_task: HashMap<_, _> = sources
        .goals
        .iter()
        .flat_map(|g| &g.work)
        .map(|w| (&w.task, w))
        .collect();
    let journal = works(sources.journal);
    let decided: Vec<String> = deciding(sources.journal, &threads, sources.questions)
        .map(|(_, thread)| thread.id.clone())
        .collect();
    let mains: Vec<String> = super::lifecycle::all(db)?
        .iter()
        .filter(|c| c.commission.role == "main" && c.revoked_at.is_none())
        .flat_map(|c| {
            c.commission
                .sessions
                .iter()
                .cloned()
                .chain(c.session.clone())
        })
        .collect();
    threads
        .into_iter()
        .map(|thread| {
            let interpretation =
                interpretation(&mut times, &thread, sources, (&interpretations, &journal))?;
            let frame = interpretation
                .as_ref()
                .and_then(|i| sources.frames.iter().find(|f| f.id == i.frame));
            let task = match &thread.target {
                Target::Task { id } => sources.journal.tasks.iter().find(|t| t.id == *id),
                _ => None,
            };
            let adopted = sources
                .wiki
                .publications
                .iter()
                .find(|p| p.publication.thread == thread.id && p.head);
            let work = task.and_then(|t| by_task.get(&t.id));
            let facts = generated::Thread {
                asked: decided.contains(&thread.id),
                assessing: work.is_some_and(|w| {
                    let mine = sources.actor == Some(w.judge.as_str());
                    generated::assessing(mine, w.undecided, w.held, w.queued, w.phase)
                }),
                outdated: sources.questions.iter().any(|q| {
                    (q.state == Asking::Stale || (q.state == Asking::Mending && !q.current))
                        && q.question.thread == thread.id
                        && sources
                            .actor
                            .is_some_and(|actor| mains.iter().any(|m| m == actor))
                }) && task.map(|t| t.state.phase)
                    != Some(crate::journal::generated::Phase::Cancelled),
                framed: frame.is_some(),
                current: interpretation.as_ref().is_some_and(|i| i.current),
                raised: frame.map_or(Attention::None, |f| f.attention),
                published: adopted.is_some(),
                verified: adopted.is_some_and(|p| p.current),
                phase: task.map(|t| t.state.phase),
                owned: thread.session.is_some(),
                commander: sources.actor == Some("commander"),
                pending: sources
                    .delivery
                    .pending
                    .iter()
                    .any(|p| p.thread == thread.id),
            };
            let status = generated::status(&facts);
            let spoken = sources
                .comments
                .iter()
                .any(|c| c.thread == thread.id && c.actor == "commander");
            Ok(ThreadView {
                status: Status {
                    state: generated::status_name(status),
                    label: generated::status_label(spoken, status),
                    needs_me: generated::needs_me(&facts),
                    also_needs_me: generated::also_needs_me(&facts),
                },
                interpretation,
                thread,
            })
        })
        .collect()
}

/// The questions the viewer must decide, in the order they were asked, each with its conversation.
fn deciding<'a>(
    journal: &'a Journal,
    threads: &'a [Thread],
    questions: &'a [QuestionView],
) -> impl Iterator<Item = (&'a QuestionView, &'a Thread)> {
    questions.iter().filter_map(move |q| {
        let thread = threads.iter().find(|t| t.id == q.question.thread)?;
        let work = match &thread.target {
            Target::Task { id } => journal.tasks.iter().find(|t| t.id == *id),
            _ => None,
        };
        generated::decides(q.state, work.map(|t| t.state.phase)).then_some((q, thread))
    })
}

fn works(journal: &Journal) -> Vec<generated::Work> {
    let work = |task: &crate::journal::types::Task| generated::Work {
        task: task.id.clone(),
        mission: task.mission.clone(),
    };
    journal.tasks.iter().map(work).collect()
}

/// Whether a question is listed as a decision: open for the viewer, or being redone.
/// A question being redone stays on the level-0 list with a redoing badge so it does not vanish
/// behind a bare 'no decision' line, while the thread standing keeps reading the stale signal.
fn listed(state: Asking, phase: Option<crate::journal::generated::Phase>) -> bool {
    generated::decides(state, phase)
        || (state == Asking::Mending && phase != Some(crate::journal::generated::Phase::Cancelled))
}

/// The questions waiting for the viewer, longest waiting first; `questions` are in asked order.
pub fn decisions(
    journal: &Journal,
    threads: &[Thread],
    questions: &[QuestionView],
) -> Vec<Decision> {
    let works = works(journal);
    let missions: Vec<String> = journal.missions.iter().map(|m| m.id.clone()).collect();
    questions
        .iter()
        .filter_map(|q| {
            let thread = threads.iter().find(|t| t.id == q.question.thread)?;
            let work = match &thread.target {
                Target::Task { id } => journal.tasks.iter().find(|t| t.id == *id),
                _ => None,
            };
            listed(q.state, work.map(|t| t.state.phase)).then_some((q, thread, work))
        })
        .map(|(asked, thread, work)| {
            let goal = generated::goal_of(&object(&thread.target), &missions, &works);
            let mission = goal
                .as_ref()
                .and_then(|id| journal.missions.iter().find(|m| &m.id == id));
            // A decision on a task stands with the product its work runs in, as the task does.
            let ran = work.and_then(|task| task.repository.clone());
            Decision {
                repository: mission.map(|m| repository::repository_of(&ran, &m.repository)),
                goal,
                question: asked.question.id.clone(),
                thread: thread.id.clone(),
            }
        })
        .collect()
}

pub fn goals(
    journal: &Journal,
    threads: &[Thread],
    questions: &[QuestionView],
    mut placements: HashMap<String, placement::Placement>,
    mut starts: HashMap<String, StartHold>,
) -> Vec<Goal> {
    let asks: Vec<_> = questions
        .iter()
        .map(|q| {
            let target = threads.iter().find(|t| t.id == q.question.thread);
            let affects: Vec<_> = q.question.affects.iter().filter_map(object).collect();
            (target.and_then(|t| object(&t.target)), affects, q.state)
        })
        .collect();
    journal
        .missions
        .iter()
        .map(|mission| {
            let work: Vec<_> = journal
                .tasks
                .iter()
                .filter(|task| task.mission == mission.id)
                .map(|task| {
                    let asked = |yours: bool| {
                        asks.iter().any(|(target, affects, state)| {
                            (!yours || *state == Asking::Yours)
                                && generated::undecided(&task.id, target, affects, *state)
                        })
                    };
                    let undecided = asked(false);
                    let square = generated::condition_square(task.state.phase, undecided);
                    let start = starts.remove(&task.id);
                    let mut standing = generated::work_label(
                        asked(true),
                        undecided,
                        start.is_some(),
                        start.as_ref().is_some_and(|hold| hold.kind == "unread"),
                        task.state.phase,
                    );
                    if let Some(hold) = start.as_ref().filter(|hold| !hold.who.is_empty()) {
                        standing = format!("{standing} · {}", hold.who);
                    }
                    GoalWork {
                        repository: repository::repository_of(
                            &task.repository,
                            &mission.repository,
                        ),
                        conditions: conditions_of(
                            &task.requirements().title,
                            &task.requirements().requirements,
                        )
                        .into_iter()
                        .map(|text| GoalCondition { text, square })
                        .collect(),
                        task: task.id.clone(),
                        title: task.requirements().title.clone(),
                        judge: task.requirements().consumer.clone(),
                        phase: task.state.phase,
                        label: generated::phase_label(task.state.phase),
                        standing,
                        start,
                        queued: false,
                        held: false,
                        undecided,
                        accepted: None,
                        since: None,
                        why: None,
                    }
                })
                .collect();
            let phases: Vec<_> = work.iter().map(|w| w.phase).collect();
            let area = placements.remove(&mission.id);
            Goal {
                title: placement::title(area.as_ref(), mission),
                area,
                repository: repository::repository_of(&None, &mission.repository),
                mission: mission.id.clone(),
                closed: generated::goal_closed(&phases),
                met: generated::met(&phases),
                dropped: generated::dropped(&phases),
                untouched: generated::untouched(work.iter().any(|w| w.undecided), &phases),
                work,
                pulse: Pulse::default(),
            }
        })
        .collect()
}

/// Marks each message against what its conversation's adopted knowledge and latest interpretation read.
pub fn mark(comments: &mut [Comment], frames: &[Frame], wiki: &Wiki) {
    let mut places = HashMap::<String, u64>::new();
    for comment in comments {
        let is_notice = matches!(
            comment.source_kind.as_str(),
            "report_notice" | "wait_notice" | "landing_review"
        );
        if is_notice {
            comment.mark = generated::Mark::Covered;
            continue;
        }
        let adopted = wiki
            .publications
            .iter()
            .find(|p| p.publication.thread == comment.thread && p.head)
            .map(|p| p.publication.basis.as_ref().map_or(0, |b| b.coverage.count));
        let interpreted = frames
            .iter()
            .rev()
            .find(|f| f.thread == comment.thread)
            .map(|f| f.basis.coverage.count);
        let place = places.entry(comment.thread.clone()).or_insert(0);
        comment.mark = generated::mark(adopted, interpreted, *place);
        *place += 1;
    }
}

pub fn order(conditions: &mut [Condition]) {
    conditions.sort_by(|a, b| {
        generated::urgency(a.level)
            .cmp(&generated::urgency(b.level))
            .then_with(|| a.subject.cmp(&b.subject))
    });
}
