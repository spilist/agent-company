use super::{
    ScreenProgress, comments, load_session, reach, read_comments, sessions, standing, task_view,
};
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
use std::{collections::HashSet, path::Path};

mod tag;
mod task_reads;
use tag::tag;
use task_reads::Common;
pub(in crate::workspace) use task_reads::{TaskReads, conditional_snapshot};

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
    /// The one board to answer; without it every board is drawn, with every relayed message.
    pub scope: Option<&'a str>,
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

pub(super) fn read<T>(root: &Path, consume: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    super::schema(&tx)?;
    consume(&tx)
}

/// The first screen and one board read the rows that decide them; other readers read every row.
fn narrow<'a>(kind: SnapshotKind, screen: Option<&Screen<'a>>) -> Option<reach::Reach<'a>> {
    #[cfg(test)]
    if WHOLE.get() {
        return None;
    }
    let scope = screen.and_then(|screen| screen.scope);
    (kind == SnapshotKind::First || scope.is_some()).then(|| reach::Reach {
        scope,
        selected: screen.and_then(|screen| screen.selected),
    })
}

#[cfg(test)]
thread_local! {
    /// Builds a narrow answer from every row instead, as the comparison's other side.
    pub(in crate::workspace) static WHOLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// What the open conversation was interpreted into, and what became of its own target.
fn linked(interpretations: &[Value], selected: Option<&Thread>) -> HashSet<String> {
    let Some(thread) = selected else {
        return HashSet::new();
    };
    let target = match &thread.target {
        Target::Task { id } | Target::Mission { id } => Some(id.as_str()),
        _ => None,
    };
    interpretations
        .iter()
        .filter(|row| row["thread"] == thread.id || target.is_some_and(|id| row["object"] == id))
        .filter_map(|row| row["object"].as_str().map(str::to_owned))
        .collect()
}

/// The goals another session proposed to main, still unanswered.
fn goal_proposals(
    tx: &Connection,
    session: Option<&str>,
) -> Result<Vec<crate::workspace::owed::OwedReply>> {
    let owed = crate::workspace::owed::goal_proposals(tx, session)?;
    #[cfg(test)]
    let owed = match WHOLE.get() {
        true => history::look(tx, session)?.owed_replies,
        false => owed,
    };
    let proposed = owed.into_iter().filter(|r| r.goal_proposal.is_some());
    Ok(proposed.collect())
}

/// Leaves the work and goals of the conversations one session sees.
fn keep_session(journal: &mut journal::types::Journal, visible: &[Thread]) {
    journal.tasks.retain(|task| {
        visible
            .iter()
            .any(|t| matches!(&t.target,Target::Task{id} if id == &task.id))
    });
    journal.missions.retain(|mission| {
        journal.tasks.iter().any(|t| t.mission == mission.id)
            || visible
                .iter()
                .any(|t| matches!(&t.target,Target::Mission{id} if id == &mission.id))
    });
    journal.entries.retain(|entry| {
        journal.tasks.iter().any(|t| t.id == entry.receipt.object)
            || journal
                .missions
                .iter()
                .any(|m| m.id == entry.receipt.object)
    });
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
    let reach = narrow(kind, screen.as_ref()).filter(|_| task.is_none());
    let first = kind == SnapshotKind::First;
    let every = match common {
        Some(common) => common.every.clone(),
        None if reach.is_some() => threads::outline(tx)?,
        None => threads::all(tx)?,
    };
    let placements = repositories::placement::current(tx)?;
    let chosen = reach.as_ref().and_then(|r| r.selected);
    let chosen = chosen.and_then(|id| every.iter().find(|t| t.id == id));
    let mut drawn = None;
    let mut journal = if let Some(reach) = &reach {
        let missions = reach.missions(tx, &placements, chosen.map(|t| &t.target))?;
        let linked = linked(&interpretations, chosen);
        let journal = reach::journal(tx, root, !first, |task| {
            missions.contains(&task.mission)
                || linked.contains(&task.id)
                || chosen
                    .is_some_and(|t| matches!(&t.target, Target::Task { id } if *id == task.id))
        })?;
        drawn = Some((missions, linked));
        journal
    } else if kind == SnapshotKind::Look {
        history::look_journal(tx, root)?
    } else if screen.is_some() {
        history::journal_current(tx, root)?
    } else {
        history::journal(tx, root)?
    };
    measured(Phase::Journal);
    let sessions = sessions(tx)?;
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
    let grants = match reach {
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
    let mut asked_ids = Vec::new();
    let (questions, all_questions) = if let Some(reach) = &reach {
        let drawn: HashSet<&str> = every
            .iter()
            .filter(|t| reach.draws(goal_of.get(t.id.as_str()).copied(), &t.id))
            .map(|t| t.id.as_str())
            .collect();
        asked_ids = reach::questions(tx, &drawn, &reach::unfinished(&journal))?;
        let all = conversation::views(tx, asked_ids.iter().cloned(), viewer)?;
        match session {
            Some(_) => {
                let own = asked_ids.iter().cloned();
                let own = own.filter(|(_, thread)| visible.iter().any(|t| t.id == *thread));
                (conversation::views(tx, own, viewer)?, Some(all))
            }
            None => (all, None),
        }
    } else {
        (
            task_view::questions(tx, &every, &visible, viewer, task_threads.as_deref(), task)?,
            session
                .map(|_| conversation::questions(tx, &every, viewer))
                .transpose()?,
        )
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
    // Home before any stop is known, for the work and conversations its rows and checks name.
    let mut plan = board::home(
        &goals,
        &visible,
        &promises,
        &[],
        &board::Boards::default(),
        main_session.as_deref(),
        &wip,
        None,
        &reviewers,
    );
    if session.is_none() && viewer == Some("commander") {
        let asked_all = match &reach {
            Some(_) => conversation::views(tx, asked_ids.iter().cloned(), None)?,
            None => conversation::questions(tx, &every, None)?,
        };
        schedule::goal_check::read(
            tx,
            &journal,
            &mut plan.goals,
            (&every, &asked_all),
            starts,
            rev,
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
    // A board keeps the conversation of every goal proposal, wherever it is.
    let owed = match first || reach.is_some() {
        true => goal_proposals(tx, session)?,
        false => Vec::new(),
    };
    let delays = worker::holdings::blockers(root, &journal);
    let (threads, only) = match &reach {
        Some(reach) => {
            // One session's first view names the last work among its own rows, on Home and on each
            // machine.
            let own = session.map(|_| {
                let mut own = journal::types::Journal {
                    store: String::new(),
                    observed_at: String::new(),
                    missions: Vec::new(),
                    tasks: journal.tasks.clone(),
                    outcomes: Vec::new(),
                    entries: Vec::new(),
                    ..journal
                };
                keep_session(&mut own, &visible);
                own
            });
            let own = own.as_ref().unwrap_or(&journal);
            let seat = first.then(|| worker::machines::seat(root, tx, own, &sessions));
            let lasts: Vec<_> = goals
                .iter()
                .filter(|_| session.is_some())
                .map(|goal| goal.pulse.last.as_ref().map(|last| &last.thread))
                .collect();
            let named = [
                serde_json::to_value(&plan)?,
                serde_json::to_value(&seat)?,
                serde_json::to_value(&lasts)?,
                serde_json::to_value(&owed)?,
                serde_json::to_value(if first { &questions[..] } else { &[] })?,
            ];
            let (_, linked) = drawn.as_ref().ok_or("Missing the board's work")?;
            let goal = chosen.map(|t| &t.target);
            let mut wanted = reach.threads(
                tx,
                &every,
                &goal_of,
                (&frames, &asked_ids),
                &reach::moving(&journal, &delays),
                &named,
            )?;
            // Every conversation of a linked task decides how the reviews of its reports stand.
            wanted.extend(every.iter().filter_map(|thread| {
                let task = matches!(&thread.target, Target::Task { id } if linked.contains(id));
                let shared = matches!(goal, Some(Target::Mission { id }) if goal_of.get(&*thread.id) == Some(&&**id));
                (task || shared).then(|| thread.id.clone())
            }));
            let mut threads = visible.clone();
            threads.retain(|t| wanted.contains(&t.id));
            threads::fill(tx, &journal, &mut threads)?;
            (threads, Some(wanted))
        }
        None => (visible.clone(), None),
    };
    let said = (screen.is_some() || first)
        .then(|| task_view::comment_facts(tx, &threads, viewer))
        .transpose()?;
    let comment_facts = said.as_ref().map(|said| &said.facts);
    let mut screen_progress = None;
    let mut comments = match screen.zip(said.as_ref()) {
        Some((screen, said)) => {
            let ordinary = |t: &str, a: &str, id: &str| said.ordinary(viewer, t, a, id);
            let preview = comments::preview(tx, &threads, screen, &ordinary)?;
            screen_progress = Some(ScreenProgress {
                readers: match &preview.selected {
                    Some(thread) => history::readers(tx, thread)?,
                    None => Vec::new(),
                },
                selected: preview.selected,
                comment_cursor: preview.comment_cursor,
                amendment_cursor: preview.amendment_cursor,
                pending: preview.pending,
                ..Default::default()
            });
            preview.comments
        }
        None if first => comments::openings(tx, &threads, viewer)?,
        None => read_comments(tx, &threads)?,
    };
    task_view::drop_controller_notices(viewer, &mut comments, comment_facts);
    measured(Phase::Conversations);
    let wiki = match screen {
        _ if first || screen.is_some() => {
            let open = screen.and_then(|screen| screen.selected);
            wiki::preview(tx, root, &journal, (&every, &threads), open, first)?
        }
        _ => wiki::project(tx, root, &threads)?,
    };
    measured(Phase::Wiki);
    let mut history = match kind {
        SnapshotKind::First => Some(History {
            owed_replies: owed,
            ..History::default()
        }),
        SnapshotKind::Look => Some(history::look(tx, session)?),
        SnapshotKind::Full if screen.is_some() => Some(history::preview(
            tx,
            session,
            &visible,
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
    let made = match common {
        Some(_) => None,
        None => Some({
            let owners = reach::owners(&journal);
            let only = only.as_ref().map(|threads| delivery::Only {
                threads,
                owners: &owners,
            });
            delivery::project(tx, None, &every, only, detail)?
        }),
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
    board::stops(
        tx, &mut goals, &every, &journal, all_asked, delivery, delays,
    )?;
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
            comments: &comments,
            wiki: &wiki,
            pending: &delivery.pending,
            comment_facts,
        },
    )?;
    if kind == SnapshotKind::Full
        && screen.is_none_or(|screen| screen.scope.is_none())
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
            brief::screen(tx, possible_answers, session, whole, detail)?
        }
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
    let goal_of = reach::goals_of(&journal, &every);
    let boards = board::boards(
        &visible,
        &goal_of,
        &goals,
        &conditions,
        &repositories,
        &retro::thread_ids(tx)?,
    );
    let stats = if kind == SnapshotKind::Look || reach.is_some() {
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
    let seat = worker::machines::seat(root, tx, &journal, &sessions);
    let idle_offer = idle_offer::project(tx, &journal, visible.iter(), &goals)?;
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
        installed.as_ref(),
        &reviewers,
    );
    home.stalled.main_receiver = board::stuck(&main_brief);
    if session.is_none() {
        home.goals = plan.goals;
    }
    if session.is_none() && task.is_none() {
        home.company(&goals, &journal, &seat.machines, plan.requests);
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
        if let Some((missions, linked)) = &drawn {
            progress.labels = reach::labels(tx, viewer, &journal, &visible, &frames, &boards)?;
            let about: HashSet<&str> = threads
                .iter()
                .filter_map(|t| match &t.thread.target {
                    Target::Task { id } => Some(id.as_str()),
                    _ => None,
                })
                .collect();
            journal.tasks.retain(|t| {
                missions.contains(&t.mission)
                    || linked.contains(&t.id)
                    || about.contains(t.id.as_str())
            });
            for goal in goals.iter_mut().filter(|g| !missions.contains(&g.mission)) {
                goal.work.retain(|work| linked.contains(&work.task));
            }
        }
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
        waiting,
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
