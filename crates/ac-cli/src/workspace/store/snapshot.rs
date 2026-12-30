use super::{Screen, View, comments, load_session, reach, read_comments, sessions, task_view};
use crate::workspace::{
    Result, authority, board, brief, conversation, delivery, drafts, duty, landing, lifecycle,
    links, promises, push, readings, repositories, retro, schedule, store::history, terminal,
    threads, types::*, wiki, wip, worker,
};
use crate::{journal, storage};
use rusqlite::Connection;
use serde_json::Value;
use std::path::Path;

mod narrow;
mod observation;
mod selection;
pub(super) mod tag;
mod task_reads;
#[cfg(test)]
pub(in crate::workspace) use narrow::WHOLE;
use narrow::{Narrow, goal_proposals, keep_session};
use observation::Observation;
pub(in crate::workspace) use selection::{Phase, Selection, SnapshotKind};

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

pub(super) fn read<T>(root: &Path, consume: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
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
        beside,
    ): (Selection<'_>, Option<Connection>),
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
    let reach = narrow::reach(kind, screen.as_ref()).filter(|_| task.is_none());
    let first = kind == SnapshotKind::First;
    let outline = threads::outline(tx)?;
    let placements = repositories::placement::current(tx)?;
    let narrowed = match &reach {
        Some(reach) => Some(Narrow::read(
            tx,
            root,
            (reach, first),
            (&outline, &placements, &interpretations),
        )?),
        None => None,
    };
    let (narrowed, near) = narrowed.unzip();
    let mut journal = if let Some(near) = near {
        near
    } else if kind == SnapshotKind::Look || screen.is_some() || task.is_some() {
        history::journal_current(tx, root)?
    } else {
        history::journal(tx, root)?
    };
    let mut every = outline.clone();
    if narrowed.is_none() {
        threads::fill(tx, &journal, &mut every)?;
    }
    measured(Phase::Journal);
    let mut sessions = sessions(tx)?;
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
    let rows = first || screen.is_some_and(|screen| !screen.opening);
    let speech = (kind != SnapshotKind::Look
        && !rows
        && screen.is_none()
        && (viewer, session, task) == (Some("commander"), None, None))
        .then(|| terminal::hear((root, delivery::recorded), &mains, &sessions));
    let mut grants = match &narrowed {
        Some(_) => authority::standing(tx)?,
        None => authority::grants(tx)?,
    };
    let commissions = lifecycle::all(tx)?;
    let reviewers = task_view::reviewers(&grants, &commissions, &journal, &mains);
    let judged = task_view::judged_threads(&every, &interpretations, &journal, session, &reviewers);
    let visible = task_view::visible_threads(&every, session, task_threads.as_deref(), &judged);
    let mut frames: Vec<Frame> = journal::store::query(
        tx,
        "SELECT document FROM workspace_frames ORDER BY sequence",
        [],
    )?;
    let goal_of = reach::goals_of(&journal, &every);
    let (questions, all_questions, asked_ids) = match &narrowed {
        Some(narrowed) => {
            let asked_ids = narrowed.questions(tx, &every, &goal_of, &journal)?;
            let (own, all) = narrow::views(tx, &asked_ids, session.map(|_| &visible[..]), viewer)?;
            (own, all, asked_ids)
        }
        None => (
            task_view::questions(tx, &every, &visible, viewer, task_threads.as_deref(), task)?,
            session
                .map(|_| conversation::questions(tx, &every, viewer))
                .transpose()?,
            Vec::new(),
        ),
    };
    let all_asked = all_questions.as_ref().unwrap_or(&questions);
    let possible_answers = brief::possible_answers(tx, viewer, &journal, &every, all_asked)?;
    let starts = worker::holdings::starts(root, &journal);
    let mut goals = board::goals(
        &journal,
        &every,
        all_asked,
        placements,
        starts.clone(),
        &mains,
    );
    retro::actions::annotate(tx, &journal, &mut goals, &mains)?;
    let wip = wip::view(tx, goals.iter().filter(|g| !g.closed).count() as u64)?;
    let landing = landing::board::standing(tx, &journal)?;
    let (perf, installed) = observed.performance;
    let rev = installed.as_ref().map(|i| i.rev.as_str());
    let asked = (questions.as_slice(), all_asked.as_slice());
    let queue = (&landing, rev);
    board::pulse(queue, asked, &mut goals, &every, &journal, tx, &reviewers)?;
    let decisions = board::decisions(&journal, &every, all_asked);
    let mut conditions = observed.conditions;
    let own_report_sequence = viewer
        .map(|actor| readings::report_sequence(tx, actor))
        .transpose()?
        .flatten();
    duty::attach(tx, &mut conditions)?;
    board::order(&mut conditions);
    frames.retain(|f| visible.iter().any(|t| t.id == f.thread));
    let interpretations: Vec<Value> = interpretations
        .into_iter()
        .filter(|i| {
            session.is_none()
                || visible
                    .iter()
                    .any(|t| i["thread"] == t.id || i["object"] == t.id)
        })
        .collect();
    let promises = promises::project(tx, &visible)?;
    let main_session = lifecycle::main_session(tx)?;
    let mut plan = board::home(
        &goals,
        &visible,
        &promises,
        &[],
        &board::Boards::default(),
        main_session.as_deref(),
        &wip,
        &reviewers,
    );
    if session.is_none() && viewer == Some("commander") {
        let mut asked_all = match task {
            Some(_) => conversation::questions(tx, &every, None)?,
            None => questions.clone(),
        };
        for asked in &mut asked_all {
            if asked.state == crate::workspace::generated::Asking::Yours {
                asked.state = crate::workspace::generated::Asking::Waiting;
            }
        }
        schedule::goal_check::read(
            tx,
            &journal,
            &mut plan.goals,
            (&every, &asked_all),
            starts,
            queue,
        )?;
    }
    if session.is_none() && task.is_none() {
        plan.requests = board::requests(
            tx,
            &visible,
            (&goals, &journal, &interpretations),
            &questions,
        )?;
    }
    measured(Phase::Board);
    let owed = match first || narrowed.is_some() {
        true => goal_proposals(tx, session)?,
        false => Vec::new(),
    };
    let only = match &narrowed {
        Some(narrowed) => {
            let named = [
                serde_json::to_value(&plan)?,
                serde_json::to_value(&owed)?,
                narrow::last_work(
                    tx,
                    root,
                    (session, first),
                    &journal,
                    &goals,
                    &visible,
                    &sessions,
                )?,
                serde_json::to_value(if first { &questions[..] } else { &[] })?,
            ];
            let moving = reach::moving(&journal);
            Some(narrowed.threads(tx, &every, &goal_of, (&frames, &asked_ids), &moving, &named)?)
        }
        None => None,
    };
    let reached = match task {
        Some(_) => Some((visible.iter().map(|t| t.id.clone()).collect(), true)),
        None => only.clone().map(|only| (only, false)),
    };
    let owners = reach::owners(&journal);
    let delivering = task_reads::deliver(beside, outline.clone(), reached, owners, detail);
    let mut threads = visible.clone();
    if let Some(only) = &only {
        threads.retain(|t| only.contains(&t.id));
        threads::fill(tx, &journal, &mut threads)?;
    }
    let said = (screen.is_some() || first)
        .then(|| task_view::comment_facts(tx, &threads, viewer))
        .transpose()?;
    let (mut comments, mut screen_progress) = match screen.zip(said.as_ref()) {
        Some((screen, said)) => comments::on_screen(tx, &threads, viewer, screen, said)?,
        None if first => (comments::openings(tx, &threads, viewer)?, None),
        None => (read_comments(tx, &threads)?, None),
    };
    let read = said.is_none().then(|| task_view::facts(&comments));
    let read = read.unwrap_or_default();
    let facts = said.as_ref().map_or(&read, |said| &said.facts);
    task_view::drop_controller_notices(viewer, &mut comments, facts);
    measured(Phase::Conversations);
    let mut wiki = match screen {
        _ if first || screen.is_some() => {
            let open = screen.and_then(|screen| screen.selected);
            board::preview::preview(tx, root, &journal, &threads, open, first)?
        }
        _ => wiki::project(tx, root, &threads)?,
    };
    measured(Phase::Wiki);
    let mut history = match kind {
        SnapshotKind::First => Some(history::owing(owed)),
        SnapshotKind::Look => Some(history::owing(history::owed_replies(tx, session)?)),
        SnapshotKind::Full => Some(history::of_task(
            tx,
            (session, task, task_threads.as_deref()),
            if screen.is_some() { &visible } else { &threads },
            if screen.is_some() {
                &[]
            } else {
                &interpretations
            },
            &mut comments,
            promises.clone(),
        )?),
    };
    measured(Phase::History);
    let whole = delivering(tx)?;
    let mut own = session
        .map(|session| delivery::of_session(tx, &whole, session))
        .transpose()?;
    let task_brief = if task.is_some() {
        Some(brief::project(
            tx,
            &journal,
            possible_answers.clone(),
            (viewer, session),
            &whole,
            &every,
            detail,
        )?)
    } else {
        None
    };
    if let (Some(own), Some(ids)) = (own.as_mut(), task_threads.as_deref()) {
        task_view::delivery(own, ids);
    }
    let delivery = own.as_ref().unwrap_or(&whole);
    let works = goals.iter_mut().flat_map(|g| &mut g.work);
    board::stops(tx, works, &every, &journal, all_asked, (delivery, &landing))?;
    measured(Phase::Delivery);
    let (told, progress) = (said.as_ref().map(|s| &s.messages), screen_progress.as_mut());
    board::mark(&mut comments, &frames, &wiki, told, progress);
    let threads = board::threads(
        tx,
        threads,
        &board::Sources {
            actor: viewer,
            reviewers: &reviewers,
            goals: &goals,
            journal: &journal,
            frames: &frames,
            interpretations: &interpretations,
            questions: &questions,
            wiki: &wiki,
            pending: &delivery.pending,
            said: facts,
        },
    )?;
    let terminal = speech.map(terminal::read).transpose()?;
    let reader = viewer.filter(|_| rows);
    let recent = super::recent::read(tx, reader, &visible, &goals, all_asked)?;
    if let Some(history) = history.as_mut() {
        history.terminal = terminal;
    }
    let uncovered = match first {
        true => None,
        false => {
            worker::next::uncovered(tx, &journal, &goals, (&every, all_asked), &mains, viewer)?
        }
    };
    if session.is_some() {
        keep_session(&mut journal, &visible);
    }
    let main_brief = match task_brief {
        Some(brief) => brief,
        None if screen.is_some() || first => {
            brief::screen(tx, possible_answers, session, &whole, detail)?
        }
        None => brief::project(
            tx,
            &journal,
            possible_answers,
            (viewer, session),
            &whole,
            &every,
            detail,
        )?,
    };
    goals.retain(|goal| journal.missions.iter().any(|m| m.id == goal.mission));
    let uncovered = uncovered.filter(|open| journal.missions.iter().any(|m| m.id == open.mission));
    let offered = super::selection_view::board(
        tx,
        (&journal, &goals, &sessions),
        (&every, &visible, all_asked),
        (perf.degraded(), &reviewers, uncovered.as_ref()),
    )?;
    let repositories = observed.repositories.shown();
    let goal_of = reach::goals_of(&journal, &every);
    let boards = board::boards(
        &visible,
        &goal_of,
        &goals,
        &conditions,
        &repositories,
        &retro::thread_ids(tx)?,
    );
    if let Some(screen) = screen {
        let open = threads
            .iter()
            .find(|t| screen.selected == Some(&t.thread.id));
        let cards = super::linked::cards(open.map(|t| &t.thread), &interpretations, &journal);
        board::preview::settle(tx, &journal, (&threads, &boards), screen, &cards, &mut wiki)?;
    }
    let seat = worker::machines::seat(root, tx, &journal, &sessions, landing::queue::enabled())?;
    let links = match kind {
        SnapshotKind::Look | SnapshotKind::First => Vec::new(),
        _ => links::all(&boards, &wiki, &repositories),
    };
    let mut home = board::home(
        &goals,
        &visible,
        &promises,
        &conditions,
        &boards,
        main_session.as_deref(),
        &wip,
        &reviewers,
    );
    home.stalled.main_receiver = board::stuck(&main_brief);
    if session.is_none() && viewer == Some("commander") {
        home.external_pulls = match landing::external_pulls::snapshot(root) {
            Ok(snapshot) => snapshot,
            Err(_) => Some(
                serde_json::json!({"repository":"spilist/agent-company","state":"unknown","pulls":[]}),
            ),
        };
        if conditions.iter().any(|condition| {
            condition.subject == "External contributions" && condition.level == Level::Unknown
        }) {
            if let Some(snapshot) = &mut home.external_pulls {
                snapshot["state"] = serde_json::json!("unknown");
            }
        }
    }
    if session.is_none() {
        home.checks(plan.goals);
    }
    if session.is_none() && task.is_none() {
        let machines = seat.machines.iter().map(|m| m.activity()).collect();
        home.company(machines, plan.requests);
    }
    let waiting = board::waiting(
        &goals,
        &visible,
        &threads,
        &decisions,
        viewer,
        session.is_some(),
        &reviewers,
    );
    if let Some(progress) = screen_progress.as_mut() {
        progress.recent_reports = super::linked::recent_reports(&journal);
        if screen.is_some_and(|screen| screen.scope.is_some()) {
            progress.labels = reach::labels(tx, viewer, &journal, &visible, &frames, &boards)?;
        }
        if let Some(narrowed) = &narrowed {
            narrowed.trim(&mut journal, &mut goals, &threads);
        }
    }
    if let Some(task) = task {
        for goal in &mut goals {
            goal.work.retain(|work| work.task == task);
        }
        goals.retain(|goal| !goal.work.is_empty());
        let named = task_reads::named(session, &visible, &comments, &interpretations);
        grants.retain(|grant| named.contains(grant.grant.session.as_str()));
        sessions.retain(|row| named.contains(row.id.as_str()));
    }
    let devices = observed.devices.as_ref();
    Ok(View {
        screen_progress,
        recent,
        task: task.map(str::to_owned),
        history,
        schema: "ac.workspace.v3",
        actor: viewer.map(Into::into),
        grants,
        commissions,
        frames,
        questions,
        waiting,
        decisions,
        interpretations,
        goals,
        next: offered.next,
        uncovered,
        boards,
        links,
        repositories,
        schedules: schedule::project(tx, session.is_none() && viewer == Some("commander"))?,
        journal,
        sessions: mains.named(sessions),
        threads,
        comments,
        wiki,
        delivery: own.unwrap_or(whole),
        drafts: drafts::all(tx, viewer)?,
        conditions,
        own_report_sequence,
        occurrences: observed.occurrences,
        main_conversation: duty::main_conversation(tx)?,
        wip,
        home,
        idle_offer: offered.idle_offer,
        selection: if session.or(task).is_some() {
            Vec::new()
        } else {
            offered.selection
        },
        retro: retro::view(tx)?,
        seat,
        main_brief,
        push_devices: devices.map(|state| state.registered),
        push_decisions: devices.map(|state| state.enabled),
        push_delivery: push::delivery_status(tx, None).ok(),
        perf,
        installed,
    })
}

#[cfg(test)]
mod tests;
