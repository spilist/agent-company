mod derived;
pub(super) mod generated;
mod waiting;
pub use waiting::{Wait, pulse, waiting};
pub(super) use waiting::{queue_steps, recorded_wait};
mod fold;
mod home;
pub use home::*;
mod mark;
pub use mark::mark;
mod row;
pub(in crate::workspace) use row::{asks, work_row};
mod view;
pub use view::*;

use super::repositories::{Shown, generated as repository, placement};
use super::{Result, delivery, types::*, wiki::Wiki};
use crate::journal::{Journal, outcomes};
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
    for receipt in &sources.changes {
        if objects.contains(&receipt.object) {
            entries.push(times.millis(&receipt.recorded_at)?);
        }
    }
    Ok(Some(Interpretation {
        frame: frame.id.clone(),
        current: generated::frame_current(
            frame.basis == thread.context.basis,
            times.millis(&frame.recorded_at)?,
            &entries,
        ),
    }))
}

pub struct Sources<'a> {
    pub goals: &'a [Goal],
    pub actor: Option<&'a str>,
    pub reviewers: &'a HashMap<String, String>,
    pub journal: &'a Journal,
    pub changes: Vec<&'a crate::journal::types::Receipt>,
    pub frames: &'a [Frame],
    pub interpretations: &'a [Value],
    pub questions: &'a [QuestionView],
    pub comments: &'a [Comment],
    pub wiki: &'a Wiki,
    pub pending: &'a [delivery::Pending],
    pub comment_facts: Option<&'a std::collections::HashMap<String, super::store::CommentFacts>>,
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
    let made = derived::Index::new(sources.interpretations, sources.journal);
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
    let commander = sources.actor == Some("commander");
    let seen = fold::Seen::load(db, commander)?;
    let latest: HashMap<String, i64> = db
        .prepare_cached("SELECT thread,MAX(sequence) FROM workspace_comments GROUP BY thread")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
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
                    w.assessing(sources.actor) && sources.reviewers.contains_key(&w.task)
                }),
                outdated: sources.questions.iter().any(|q| {
                    q.state == Asking::Stale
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
                pending: sources.pending.iter().any(|p| p.thread == thread.id),
            };
            let status = generated::status(&facts);
            let comment_facts = sources.comment_facts.and_then(|rows| rows.get(&thread.id));
            let ordinary = |c: &&Comment| {
                c.thread == thread.id
                    && c.actor != "controller"
                    && !c.landing_review
                    && !matches!(
                        c.source_kind.as_str(),
                        "report_notice" | "wait_notice" | "landing_review"
                    )
            };
            let by_commander = |c: &Comment| c.actor == "commander";
            let (spoken, opened_by_commander) = comment_facts.map_or_else(
                || {
                    let mut rows = sources.comments.iter();
                    let spoken = rows
                        .clone()
                        .any(|c| c.thread == thread.id && by_commander(c));
                    (spoken, rows.find(ordinary).is_some_and(by_commander))
                },
                |row| (row.spoken, row.opened_by_commander),
            );
            let finished = task.is_some_and(|t| generated::finished(t.state.phase));
            let commander_share = sources.questions.iter().any(|q| {
                q.question.thread == thread.id
                    && q.question.respondent == "commander"
                    && !matches!(
                        q.state,
                        Asking::Answered | Asking::Withdrawn | Asking::Superseded
                    )
            });
            let needs_me = generated::needs_me(&facts);
            let also_needs_me = generated::also_needs_me(&facts);
            let share = commander_share || needs_me || also_needs_me;
            let done = seen.done(
                commander,
                &thread.id,
                &thread.context.coverage.digest,
                finished,
                share,
                task,
                sources.comments,
                comment_facts,
            );
            Ok(ThreadView {
                status: Status {
                    state: generated::status_name(status),
                    label: generated::status_label(spoken, status),
                    needs_me,
                    also_needs_me,
                },
                opened_by_commander,
                latest_sequence: latest.get(&thread.id).copied().unwrap_or(0),
                finished,
                commander_share,
                done,
                fold_revision: seen.revision(&thread.id),
                interpretation,
                derived: made.of(&thread.id, &by_task),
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
            generated::decides(q.state, work.map(|t| t.state.phase)).then_some((q, thread, work))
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

pub fn goals<C>(
    journal: &Journal,
    threads: &[Thread<C>],
    questions: &[QuestionView],
    mut placements: HashMap<String, placement::Placement>,
    mut starts: HashMap<String, StartHold>,
    mains: &crate::workspace::lifecycle::Mains,
) -> Vec<Goal> {
    let asks = asks(threads, questions);
    let mut by_mission = outcomes::by_mission(&journal.tasks);
    journal
        .missions
        .iter()
        .map(|mission| {
            let tasks = by_mission.remove(mission.id.as_str()).unwrap_or_default();
            let work_key = outcomes::work_key(tasks.iter().copied());
            let outcome =
                outcomes::applied(&journal.outcomes, &mission.id, &work_key).map(|row| row.outcome);
            let work: Vec<_> = tasks
                .into_iter()
                .map(|task| {
                    work_row(
                        task,
                        &mission.repository,
                        threads,
                        &asks,
                        starts.remove(&task.id),
                        mains,
                    )
                })
                .collect();
            let phases: Vec<_> = work.iter().map(|w| w.phase).collect();
            let closed = generated::goal_closed(outcome, &phases);
            let awaiting = !closed && !phases.is_empty() && generated::work_finished(&phases);
            let area = placements.remove(&mission.id);
            Goal {
                title: placement::title(area.as_ref(), mission),
                area,
                repository: repository::repository_of(&None, &mission.repository),
                mission: mission.id.clone(),
                closed,
                outcome: if closed { outcome } else { None },
                awaiting_outcome: awaiting,
                work_key,
                met: generated::met(&phases),
                dropped: generated::dropped(&phases),
                untouched: generated::untouched(work.iter().any(|w| w.undecided), &phases),
                work,
                pulse: Pulse::default(),
            }
        })
        .collect()
}

pub fn order(conditions: &mut [Condition]) {
    conditions.sort_by(|a, b| {
        generated::urgency(a.level)
            .cmp(&generated::urgency(b.level))
            .then_with(|| a.subject.cmp(&b.subject))
    });
}
