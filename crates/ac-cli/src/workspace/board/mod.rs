pub(super) mod generated;

use super::{Result, delivery, types::*, wiki::Wiki};
use crate::journal::Journal;
use generated::Asking;
use rusqlite::Connection;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;

/// A conversation's standing for the one looking at it.
#[derive(Debug, Serialize)]
pub struct Status {
    pub state: String,
    pub label: String,
    pub needs_me: bool,
    /// Needs the viewer without holding a question for them; level 0 lists it beside the decisions.
    pub also_needs_me: bool,
}

/// A question waiting for the viewer's decision, as level 0 lists it first.
#[derive(Debug, Serialize)]
pub struct Decision {
    pub question: String,
    pub thread: String,
    /// The mission the question's conversation is about, directly or through its task.
    pub goal: Option<String>,
}

/// The interpretation a conversation is read by, and whether it still stands.
#[derive(Debug, Serialize)]
pub struct Interpretation {
    pub frame: String,
    pub current: bool,
}

#[derive(Debug, Serialize)]
pub struct ThreadView {
    #[serde(flatten)]
    pub thread: Thread,
    pub status: Status,
    pub interpretation: Option<Interpretation>,
}

#[derive(Debug, Serialize)]
pub struct Goal {
    pub mission: String,
    pub title: String,
    pub closed: bool,
    pub met: u64,
    pub dropped: u64,
    pub untouched: bool,
    pub work: Vec<GoalWork>,
}

#[derive(Debug, Serialize)]
pub struct GoalWork {
    pub task: String,
    pub title: String,
    pub judge: String,
    pub phase: crate::journal::generated::Phase,
    pub label: String,
    pub standing: String,
    pub undecided: bool,
    /// The task's numbered completion conditions, each drawn as one square.
    pub conditions: Vec<GoalCondition>,
}

#[derive(Debug, Serialize)]
pub struct GoalCondition {
    pub text: String,
    pub square: generated::Square,
}

/// One whiteboard of level 0: a goal's, an area's, or the one for everything else.
#[derive(Debug, Serialize)]
pub struct Whiteboard {
    /// `mission:ID`, `area:ID` or `other`; the page's address of the board.
    pub key: String,
    pub kind: &'static str,
    pub title: String,
    pub threads: Vec<String>,
    /// The goals whose area this is.
    pub goals: Vec<String>,
    /// The standing checks that belong here.
    pub readings: Vec<String>,
}

/// What has no area, counted so that the lack stays visible.
#[derive(Debug, Serialize)]
pub struct NoArea {
    pub goals: u64,
    pub threads: u64,
}

#[derive(Debug, Serialize)]
pub struct Boards {
    pub list: Vec<Whiteboard>,
    pub no_area: NoArea,
}

#[derive(serde::Deserialize)]
struct Areas {
    areas: Vec<Area>,
}

#[derive(serde::Deserialize)]
struct Area {
    id: String,
    name: String,
}

/// The area that holds the standing checks of the legacy runtime: its evidence in `docs/Areas.yaml`
/// names them as the conditions of the company's work.
const READINGS_AREA: &str = "company";

fn areas() -> Vec<(String, String)> {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/Areas.yaml"
    ));
    serde_saphyr::from_str::<Areas>(source)
        .map(|areas| areas.areas.into_iter().map(|a| (a.id, a.name)).collect())
        .unwrap_or_default()
}

/// The numbered lines of a task's requirements; a task with none is one condition, its title.
pub(super) fn conditions_of(title: &str, requirements: &str) -> Vec<String> {
    let mut found: Vec<String> = vec![];
    for line in requirements.lines() {
        let digits = line.chars().take_while(char::is_ascii_digit).count();
        if digits > 0 && line[digits..].starts_with(". ") {
            found.push(line[digits + 2..].trim().to_owned());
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
) -> Boards {
    let works = works(journal);
    let missions: Vec<String> = journal.missions.iter().map(|m| m.id.clone()).collect();
    let goal_of =
        |view: &ThreadView| generated::goal_of(&object(&view.thread.target), &missions, &works);
    let claims: Vec<(String, String)> = vec![];
    let goal_boards = |closed: bool| -> Vec<Whiteboard> {
        goals
            .iter()
            .filter(|goal| goal.closed == closed)
            .map(|goal| Whiteboard {
                key: format!("mission:{}", goal.mission),
                kind: "goal",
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
    for (id, name) in areas() {
        let owned = |goal: &&Goal| {
            generated::area_of(&Some(goal.mission.clone()), &claims).as_deref() == Some(&id)
        };
        list.push(Whiteboard {
            key: format!("area:{id}"),
            kind: "area",
            title: name,
            threads: vec![],
            goals: goals
                .iter()
                .filter(owned)
                .map(|g| g.mission.clone())
                .collect(),
            readings: if id == READINGS_AREA {
                readings.iter().map(|r| r.subject.clone()).collect()
            } else {
                vec![]
            },
        });
    }
    list.push(Whiteboard {
        key: "other".into(),
        kind: "other",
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
    let journal = works(sources.journal);
    let decided: Vec<String> = deciding(sources.journal, &threads, sources.questions)
        .map(|(_, thread)| thread.id.clone())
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
            let asks = |state| {
                sources
                    .questions
                    .iter()
                    .any(|q| q.question.thread == thread.id && q.state == state)
            };
            let adopted = sources
                .wiki
                .publications
                .iter()
                .find(|p| p.publication.thread == thread.id && p.head);
            let facts = generated::Thread {
                asked: decided.contains(&thread.id),
                consumer: task
                    .is_some_and(|t| sources.actor == Some(t.requirements().consumer.as_str())),
                outdated: asks(Asking::Stale),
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

/// The questions waiting for the viewer, longest waiting first; `questions` are in asked order.
pub fn decisions(
    journal: &Journal,
    threads: &[Thread],
    questions: &[QuestionView],
) -> Vec<Decision> {
    let works = works(journal);
    let missions: Vec<String> = journal.missions.iter().map(|m| m.id.clone()).collect();
    deciding(journal, threads, questions)
        .map(|(asked, thread)| Decision {
            goal: generated::goal_of(&object(&thread.target), &missions, &works),
            question: asked.question.id.clone(),
            thread: thread.id.clone(),
        })
        .collect()
}

pub fn goals(journal: &Journal, threads: &[Thread], questions: &[QuestionView]) -> Vec<Goal> {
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
                    GoalWork {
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
                        standing: generated::work_label(asked(true), undecided, task.state.phase),
                        undecided,
                    }
                })
                .collect();
            let phases: Vec<_> = work.iter().map(|w| w.phase).collect();
            Goal {
                mission: mission.id.clone(),
                title: mission.current().title.clone(),
                closed: generated::goal_closed(&phases),
                met: generated::met(&phases),
                dropped: generated::dropped(&phases),
                untouched: generated::untouched(work.iter().any(|w| w.undecided), &phases),
                work,
            }
        })
        .collect()
}

/// Marks each message against what its conversation's adopted knowledge and latest interpretation read.
pub fn mark(comments: &mut [Comment], frames: &[Frame], wiki: &Wiki) {
    let mut places = HashMap::<String, u64>::new();
    for comment in comments {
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
