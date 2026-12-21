use super::{ScreenProgress, comments, load_session, read_comments, sessions, standing, task_view};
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
use std::path::Path;

mod tag;
use tag::tag;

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
    pub include_relays: bool,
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
        project(tx, root, (selection, None), observed, measured)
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
        tagged(tx, root, selection, view, revision, None, matches)
    })
}

/// One open read transaction with what every task read needs from the whole workspace. Task
/// reads that wait together are projected from it in turn, all from the same snapshot.
pub(in crate::workspace) struct TaskReads {
    db: Connection,
    revision: Option<i64>,
    common: Common,
}

struct Common {
    every: Vec<Thread>,
    delivery: delivery::Projection,
}

impl TaskReads {
    /// `revision` is observed before the transaction, so a commit between them can only make a
    /// later conditional read miss.
    pub fn open(root: &Path, revision: Option<i64>) -> Result<Self> {
        let db = storage::read_database(&root.join("journal.sqlite3"))?;
        db.execute_batch("BEGIN")?;
        super::schema(&db)?;
        let every = threads::all(&db)?;
        let delivery = delivery::project(&db, None, &every, false)?;
        let common = Common { every, delivery };
        Ok(Self {
            db,
            revision,
            common,
        })
    }

    pub fn read(
        &self,
        root: &Path,
        selection: Selection<'_>,
        view: &str,
    ) -> Result<(String, Option<View>)> {
        if selection.task.is_none() || selection.session.is_none() || selection.detail {
            return Err("Only a session's task read shares this transaction".into());
        }
        let common = Some(&self.common);
        tagged(
            &self.db,
            root,
            selection,
            view,
            self.revision,
            common,
            |_| false,
        )
    }
}

fn tagged(
    tx: &Connection,
    root: &Path,
    selection: Selection<'_>,
    view: &str,
    revision: Option<i64>,
    common: Option<&Common>,
    matches: impl FnOnce(&str) -> bool,
) -> Result<(String, Option<View>)> {
    let observed = Observation::read(tx, root)?;
    let tag = format!("\"{}\"", tag(tx, root, view, revision, &observed)?);
    let body = if matches(&tag) {
        None
    } else {
        let selected = (selection, common);
        Some(project(tx, root, selected, observed, &mut |_| {})?)
    };
    Ok((tag, body))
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
    (
        Selection {
            session,
            viewer,
            task,
            kind,
            screen,
            detail,
        },
        common,
    ): (Selection<'_>, Option<&Common>),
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
    let every = match common {
        Some(common) => common.every.clone(),
        None => threads::all(tx)?,
    };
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
    let starts = worker::holdings::starts(root, &journal);
    let mut goals = board::goals(
        &journal,
        &every,
        all_asked,
        repositories::placement::current(tx)?,
        starts.clone(),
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
        SnapshotKind::First => {
            if comments.iter().any(|c| {
                c.id.starts_with("mcp-") && c.body.starts_with(crate::workspace::mcp::GOAL_LABEL)
            }) {
                let mut history = history::look(tx, session)?;
                history.owed_replies.retain(|r| r.goal_proposal.is_some());
                Some(history)
            } else {
                None
            }
        }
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
    // Selecting unread messages is the costliest step. The brief needs main's rows whoever
    // reads, so the whole projection is made once and a session's rows are taken from it.
    let made = match common {
        Some(_) => None,
        None => Some(delivery::project(tx, None, &every, detail)?),
    };
    let whole = made
        .as_ref()
        .or(common.map(|common| &common.delivery))
        .ok_or("Missing delivery projection")?;
    let mut own = session
        .map(|session| delivery::of_session(tx, whole, session))
        .transpose()?;
    let task_brief = if task.is_some() {
        Some(brief::project(
            tx,
            &journal,
            possible_answers.clone(),
            session,
            whole,
            &every,
            detail,
        )?)
    } else {
        None
    };
    if let (Some(own), Some(ids)) = (own.as_mut(), task_threads.as_deref()) {
        task_view::delivery(own, ids);
    }
    let delivery = own.as_ref().unwrap_or(whole);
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
            delivery,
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
    let uncovered =
        worker::next::uncovered(tx, &journal, &goals, (&every, all_asked), &mains, viewer)?;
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
        None if screen.is_some() => brief::screen(tx, possible_answers, session, whole, detail)?,
        None => brief::project(
            tx,
            &journal,
            possible_answers,
            session,
            whole,
            &every,
            detail,
        )?,
    };
    goals.retain(|goal| journal.missions.iter().any(|m| m.id == goal.mission));
    let uncovered = uncovered.filter(|open| journal.missions.iter().any(|m| m.id == open.mission));
    let next = worker::next::project(
        tx,
        &journal,
        &goals,
        (&every, all_asked),
        &perf,
        &reviewers,
        uncovered.as_ref(),
    )?;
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
    let mut home = board::home(
        &goals,
        &threads,
        &promises,
        &conditions,
        &boards,
        &main_brief,
        &wip,
        installed.as_ref(),
    );
    if session.is_none() && viewer == Some("commander") {
        let asked_all = conversation::questions(tx, &every, None)?;
        schedule::goal_check::read(
            tx,
            &journal,
            &mut home.goals,
            (&every, &asked_all),
            starts,
            rev,
        )?;
    }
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
        next,
        uncovered,
        boards,
        links,
        repositories,
        stats,
        schedules: schedule::project(tx, session.is_none() && viewer == Some("commander"))?,
        journal,
        sessions,
        threads,
        comments,
        wiki,
        delivery: own.or(made).ok_or("Missing delivery projection")?,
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

#[cfg(test)]
mod tests;
