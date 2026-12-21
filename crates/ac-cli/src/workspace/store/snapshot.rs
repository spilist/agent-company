use super::{comments, load_session, read_comments, sessions, standing, task_view};
use crate::workspace::{
    Result, authority, board, brief, conversation, delivery, drafts, duty, idle_offer, lifecycle,
    links,
    perf::{self, Phase},
    promises, push, readings, repositories, retro, schedule, stats,
    store::history,
    threads,
    types::*,
    wiki, wip, worker,
};
use crate::{journal, storage};
use rusqlite::Connection;
use serde_json::Value;
use std::{fs, path::Path};
/// The workspace as `viewer` sees it; `session` narrows it to that session's conversations.
pub fn show(root: &Path, session: Option<&str>, viewer: Option<&str>) -> Result<View> {
    snapshot(
        root,
        Selection {
            session,
            viewer,
            task: None,
            kind: SnapshotKind::Full,
            screen: None,
            detail: true,
        },
        &mut |_| {},
    )
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::workspace) enum SnapshotKind {
    Full,
    First,
    Look,
}

#[derive(Clone, Copy)]
pub(in crate::workspace) struct Screen<'a> {
    pub selected: Option<&'a str>,
    pub after: Option<i64>,
    pub amended_after: Option<u64>,
}

pub(in crate::workspace) struct Selection<'a> {
    pub session: Option<&'a str>,
    pub viewer: Option<&'a str>,
    pub task: Option<&'a str>,
    pub kind: SnapshotKind,
    pub screen: Option<Screen<'a>>,
    pub detail: bool,
}
pub(in crate::workspace) fn snapshot(
    root: &Path,
    selection: Selection<'_>,
    measured: &mut dyn FnMut(Phase),
) -> Result<View> {
    read(root, |tx| {
        measured(Phase::Open);
        let observed = Observation::read(tx, root)?;
        measured(Phase::Inputs);
        project(tx, root, selection, observed, measured)
    })
}
pub(in crate::workspace) fn conditional_snapshot(
    root: &Path,
    selection: Selection<'_>,
    view: &str,
    revision: Option<i64>,
    matches: impl FnOnce(&str) -> bool,
) -> Result<(String, Option<View>)> {
    read(root, |tx| {
        let observed = Observation::read(tx, root)?;
        let tag = format!("\"{}\"", tag(tx, root, view, revision, &observed)?);
        let body = if matches(&tag) {
            None
        } else {
            Some(project(tx, root, selection, observed, &mut |_| {})?)
        };
        Ok((tag, body))
    })
}

struct Observation {
    conditions: Vec<Condition>,
    occurrences: duty::Count,
    performance: (perf::Perf, Option<perf::Installed>),
    devices: Option<push::devices::ReadonlyState>,
    repositories: repositories::Observed,
}

impl Observation {
    fn read(tx: &Connection, root: &Path) -> Result<Self> {
        Ok(Self {
            conditions: standing(tx, root)?,
            occurrences: duty::count(tx)?,
            performance: perf::projection(root),
            devices: push::devices::readonly_state(root),
            repositories: repositories::Observed::read(tx)?,
        })
    }
}

fn read<T>(root: &Path, consume: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    super::schema(&tx)?;
    consume(&tx)
}

fn project(
    tx: &Connection,
    root: &Path,
    Selection {
        session,
        viewer,
        task,
        kind,
        screen,
        detail,
    }: Selection<'_>,
    observed: Observation,
    measured: &mut dyn FnMut(Phase),
) -> Result<View> {
    if let Some(id) = session
        && (task.is_none() || task_view::session_exists(tx, id)?)
    {
        load_session(tx, id)?;
    }
    let interpretations: Vec<Value> = journal::store::query(
        tx,
        "SELECT document FROM workspace_interpretations ORDER BY sequence",
        [],
    )?;
    let mut journal = if kind == SnapshotKind::Look {
        history::look_journal(tx, root)?
    } else if screen.is_some() {
        history::journal_current(tx, root)?
    } else {
        history::journal(tx, root)?
    };
    measured(Phase::Journal);
    let sessions = sessions(tx)?;
    let every = threads::all(tx)?;
    if let Some(task) = task
        && !every
            .iter()
            .any(|thread| matches!(&thread.target, Target::Task { id } if id == task))
    {
        return Err(format!("No task {task} is visible in this workspace").into());
    }
    let task_threads =
        task.map(|task| task_view::thread_ids(&every, &interpretations, &journal, task));
    let mains = lifecycle::Mains::read(tx)?;
    let grants = authority::grants(tx)?;
    let commissions = lifecycle::all(tx)?;
    let reviewers = task_view::reviewers(&grants, &commissions, &journal, &mains);
    let judged = task_view::judged_threads(&every, &interpretations, &journal, session, &reviewers);
    let threads = task_view::visible_threads(&every, session, task_threads.as_deref(), &judged);
    let comment_facts = if screen.is_some() {
        Some(task_view::comment_facts(tx, &threads)?)
    } else {
        None
    };
    let mut screen_progress = None;
    let mut comments = match screen {
        Some(screen) => {
            let preview = comments::preview(tx, &threads, screen)?;
            screen_progress = Some(ScreenProgress {
                selected: preview.selected,
                comment_cursor: preview.comment_cursor,
                amendment_cursor: preview.amendment_cursor,
                pending: preview.pending,
            });
            preview.comments
        }
        None => read_comments(tx, &threads)?,
    };
    task_view::drop_controller_notices(viewer, &mut comments, comment_facts.as_ref());
    measured(Phase::Conversations);
    let wiki = match screen {
        Some(screen) => wiki::preview(tx, root, &threads, screen.selected)?,
        None => wiki::project(tx, root, &threads)?,
    };
    measured(Phase::Wiki);
    let frames: Vec<Frame> = journal::store::query(
        tx,
        "SELECT document FROM workspace_frames ORDER BY sequence",
        [],
    )?;
    let questions =
        task_view::questions(tx, &every, &threads, viewer, task_threads.as_deref(), task)?;
    let all_questions = session
        .map(|_| conversation::questions(tx, &every, viewer))
        .transpose()?;
    let all_asked = all_questions.as_ref().unwrap_or(&questions);
    let possible_answers = brief::possible_answers(tx, viewer, &journal, &every, all_asked)?;
    let mut goals = board::goals(
        &journal,
        &every,
        all_asked,
        repositories::placement::current(tx)?,
        worker::holdings::starts(root, &journal),
        &mains,
    );
    let wip = wip::view(tx, &goals)?;
    let (perf, installed) = observed.performance;
    let rev = installed.as_ref().map(|i| i.rev.as_str());
    let asked = (questions.as_slice(), all_asked.as_slice());
    board::pulse(rev, asked, &mut goals, &every, &journal, tx, &reviewers)?;
    let decisions = board::decisions(&journal, &every, all_asked);
    let mut conditions = observed.conditions;
    let own_report_sequence = viewer
        .map(|actor| readings::report_sequence(tx, actor))
        .transpose()?
        .flatten();
    duty::attach(tx, &mut conditions)?;
    board::order(&mut conditions);
    let frames: Vec<Frame> = frames
        .into_iter()
        .filter(|f| threads.iter().any(|t| t.id == f.thread))
        .collect();
    let interpretations: Vec<Value> = interpretations
        .into_iter()
        .filter(|i| {
            session.is_none()
                || threads
                    .iter()
                    .any(|t| i["thread"] == t.id || i["object"] == t.id)
        })
        .collect();
    let promises = promises::project(tx, &threads)?;
    measured(Phase::Board);
    let mut history = match kind {
        SnapshotKind::First => None,
        SnapshotKind::Look => Some(history::look(tx, session)?),
        SnapshotKind::Full if screen.is_some() => Some(history::preview(
            tx,
            session,
            &threads,
            &mut comments,
            promises.clone(),
        )?),
        SnapshotKind::Full => {
            let sources = task_view::history_sources(&interpretations, task);
            let mut history = history::read(
                tx,
                session,
                &threads,
                &sources,
                &mut comments,
                promises.clone(),
            )?;
            task_view::owed_replies(&mut history, task_threads.as_deref());
            Some(history)
        }
    };
    measured(Phase::History);
    let mut delivery = delivery::project(tx, session, &every, detail)?;
    let task_brief = if task.is_some() {
        let complete = delivery::project(tx, None, &every, detail)?;
        Some(brief::project(
            tx,
            &journal,
            possible_answers.clone(),
            session,
            &complete,
            &every,
            detail,
        )?)
    } else {
        None
    };
    if task.is_some() {
        task_view::delivery(&mut delivery, task_threads.as_deref().unwrap());
    }
    measured(Phase::Delivery);
    board::mark(&mut comments, &frames, &wiki);
    let look_receipts;
    let changes = if (kind == SnapshotKind::Look || screen.is_some()) && !frames.is_empty() {
        look_receipts = history::frame_receipts(tx)?;
        look_receipts.iter().collect()
    } else {
        journal.entries.iter().map(|entry| &entry.receipt).collect()
    };
    let threads = board::threads(
        tx,
        threads,
        &board::Sources {
            actor: viewer,
            reviewers: &reviewers,
            goals: &goals,
            journal: &journal,
            changes,
            frames: &frames,
            interpretations: &interpretations,
            questions: &questions,
            comments: &comments,
            wiki: &wiki,
            delivery: &delivery,
            comment_facts: comment_facts.as_ref(),
        },
    )?;
    if kind == SnapshotKind::Full
        && let Some(history) = history.as_mut()
    {
        let commander = viewer == Some("commander") && session.is_none() && task.is_none();
        history.terminal = history::terminal::read(
            tx,
            root,
            commander,
            &mains,
            &sessions,
            &journal,
            (&threads, &frames),
        )?;
    }
    if session.is_some() {
        journal.tasks.retain(|task| {
            threads
                .iter()
                .any(|t| matches!(&t.thread.target,Target::Task{id} if id == &task.id))
        });
        journal.missions.retain(|mission| {
            journal.tasks.iter().any(|t| t.mission == mission.id)
                || threads
                    .iter()
                    .any(|t| matches!(&t.thread.target,Target::Mission{id} if id == &mission.id))
        });
        journal.entries.retain(|entry| {
            journal.tasks.iter().any(|t| t.id == entry.receipt.object)
                || journal
                    .missions
                    .iter()
                    .any(|m| m.id == entry.receipt.object)
        });
    }
    let main_brief = match task_brief {
        Some(brief) => brief,
        None if screen.is_some() => {
            let main_session = lifecycle::main_session(tx)?;
            let (main_receiver, waiting_delivery) = brief::main_reach(
                tx,
                main_session.as_deref(),
                session,
                &delivery,
                &every,
                detail,
            )?;
            brief::Brief {
                possible_answers,
                main_session,
                instructions: vec![],
                superseded_texts: vec![],
                open_work: vec![],
                open_promises: vec![],
                waiting_delivery,
                waiting_tasks: vec![],
                main_receiver,
            }
        }
        None => brief::project(
            tx,
            &journal,
            possible_answers,
            session,
            &delivery,
            &every,
            detail,
        )?,
    };
    goals.retain(|goal| journal.missions.iter().any(|m| m.id == goal.mission));
    let repositories = observed.repositories.shown();
    let retro_threads = retro::thread_ids(tx)?;
    let boards = board::boards(
        &journal,
        &threads,
        &goals,
        &conditions,
        &repositories,
        &retro_threads,
    );
    let stats = if kind == SnapshotKind::Look {
        None
    } else if screen.is_some() {
        let asked = stats::asked(tx, &every, all_asked)?;
        let events = stats::screen_events(tx)?;
        Some(stats::project_events(
            &journal,
            &worker::seat::never_took(root),
            &asked,
            &events,
        ))
    } else {
        Some(stats::project(
            &journal,
            &worker::seat::never_took(root),
            &stats::asked(tx, &every, all_asked)?,
        ))
    };
    let seat = {
        let status = worker::seat::status(root, tx);
        SeatStatus {
            machines: worker::machines::project(root, &journal, &sessions, &status),
            enabled: status.enabled,
            skip: status.seat.entries().to_vec(),
            unknown_skip: worker::machines::unknown_skip(root, &status.seat),
            version: status.version,
            reason: status.reason,
        }
    };
    let idle_offer = idle_offer::project(tx, &journal, threads.iter().map(|t| &t.thread), &goals)?;
    let links = match kind {
        SnapshotKind::Look => Vec::new(),
        _ => links::all(&boards, &wiki, &repositories),
    };
    let home = board::home(
        &goals,
        &threads,
        &promises,
        &conditions,
        &boards,
        &main_brief,
        &wip,
        installed.as_ref(),
    );
    let counts = observed
        .devices
        .as_ref()
        .map(|state| (state.registered, state.enabled));
    Ok(View {
        screen_progress,
        task: task.map(str::to_owned),
        history,
        schema: "ac.workspace.v3",
        actor: viewer.map(Into::into),
        grants,
        commissions,
        frames,
        questions,
        waiting: board::waiting(
            &goals,
            &threads,
            &decisions,
            viewer,
            session.is_some(),
            &reviewers,
        ),
        decisions,
        interpretations,
        goals,
        boards,
        links,
        repositories,
        stats,
        schedules: schedule::project(tx)?,
        journal,
        sessions,
        threads,
        comments,
        wiki,
        delivery,
        drafts: drafts::all(tx, viewer)?,
        conditions,
        own_report_sequence,
        occurrences: observed.occurrences,
        main_conversation: duty::main_conversation(tx)?,
        wip,
        home,
        idle_offer,
        retro: retro::view(tx)?,
        seat,
        main_brief,
        push_devices: counts.map(|(total, _)| total),
        push_decisions: counts.map(|(_, enabled)| enabled),
        push_delivery: push::delivery_status(tx, None).ok(),
        perf,
        installed,
    })
}

fn tag(
    tx: &Connection,
    root: &Path,
    view: &str,
    revision: Option<i64>,
    observed: &Observation,
) -> Result<String> {
    let conditions = serde_json::to_string(&observed.conditions)?;
    let count = serde_json::to_string(&observed.occurrences)?;
    let overdue = promises::overdue_tag(tx)?;
    let perf = serde_json::to_string(&observed.performance)?;
    let machines = worker::machines::tag(root);
    let archive = history::terminal::stamps(root);
    let devices = &observed.devices;
    let catalogs = observed.repositories.catalog_stamp();
    let files: Vec<_> = tx
        .prepare("SELECT json_extract(document,'$.path') FROM workspace_publications")?
        .query_map([], |row| row.get::<_, String>(0))?
        .map(|path| {
            Ok(fs::symlink_metadata(root.join(path?))
                .map(|file| (file.len(), file.modified().ok()))
                .ok())
        })
        .collect::<Result<_>>()?;
    // Schedules and their samples change only with this journal revision.
    let revision = revision.map_or_else(
        || format!("{:?}", std::time::SystemTime::now()),
        |revision| revision.to_string(),
    );
    Ok(storage::digest(
        format!("{view}{revision}{conditions}{count}{overdue}{perf}{machines}{archive:?}{devices:?}{catalogs:?}{files:?}")
            .as_bytes(),
    ))
}

#[cfg(test)]
mod tests;
