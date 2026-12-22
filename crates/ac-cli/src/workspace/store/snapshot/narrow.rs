use super::{Screen, SnapshotKind, reach};
use crate::{
    journal::types::Journal,
    workspace::{
        Result, board, conversation,
        owed::{self, OwedReply},
        repositories::placement::Placement,
        types::{Frame, QuestionView, Session, Target, Thread},
        worker,
    },
};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

#[cfg(test)]
thread_local! {
    pub(in crate::workspace) static WHOLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(super) fn reach<'a>(
    kind: SnapshotKind,
    screen: Option<&Screen<'a>>,
) -> Option<reach::Reach<'a>> {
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

pub(super) struct Narrow<'a> {
    reach: &'a reach::Reach<'a>,
    chosen: Option<&'a Target>,
    missions: HashSet<String>,
    linked: HashSet<String>,
}

impl<'a> Narrow<'a> {
    pub fn read(
        tx: &Connection,
        root: &Path,
        (reach, first): (&'a reach::Reach<'a>, bool),
        (every, placements, interpretations): (&'a [Thread], &HashMap<String, Placement>, &[Value]),
    ) -> Result<(Self, Journal)> {
        let chosen = reach.selected;
        let chosen = chosen.and_then(|id| every.iter().find(|t| t.id == id));
        let read = Self {
            reach,
            chosen: chosen.map(|t| &t.target),
            missions: reach.missions(tx, placements, chosen.map(|t| &t.target))?,
            linked: linked(interpretations, chosen),
        };
        let journal = reach::journal(tx, root, !first, |task| {
            read.missions.contains(&task.mission)
                || read.linked.contains(&task.id)
                || matches!(read.chosen, Some(Target::Task { id }) if *id == task.id)
        })?;
        Ok((read, journal))
    }

    pub fn questions(
        &self,
        tx: &Connection,
        every: &[Thread],
        goal_of: &HashMap<&str, &str>,
        journal: &Journal,
    ) -> Result<Vec<(String, String)>> {
        let drawn: HashSet<&str> = every
            .iter()
            .map(|t| t.id.as_str())
            .filter(|id| self.reach.draws(goal_of.get(id).copied(), id))
            .collect();
        reach::questions(tx, &drawn, &reach::unfinished(journal))
    }

    pub fn threads(
        &self,
        tx: &Connection,
        every: &[Thread],
        goal_of: &HashMap<&str, &str>,
        asked: (&[Frame], &[(String, String)]),
        moving: &HashSet<&str>,
        named: &[Value],
    ) -> Result<HashSet<String>> {
        let mut wanted = self
            .reach
            .threads(tx, every, goal_of, asked, moving, named)?;
        let of_shown_work = |thread: &&Thread| {
            let goal = goal_of.get(thread.id.as_str());
            matches!(&thread.target, Target::Task { id } if self.linked.contains(id))
                || matches!(self.chosen, Some(Target::Task { .. }) if self.chosen == Some(&thread.target))
                || matches!(self.chosen, Some(Target::Mission { id }) if goal == Some(&id.as_str()))
        };
        wanted.extend(every.iter().filter(of_shown_work).map(|t| t.id.clone()));
        Ok(wanted)
    }

    pub fn trim(
        &self,
        journal: &mut Journal,
        goals: &mut [board::Goal],
        threads: &[board::ThreadView],
    ) {
        let about: HashSet<&str> = threads
            .iter()
            .filter_map(|t| match &t.thread.target {
                Target::Task { id } => Some(id.as_str()),
                _ => None,
            })
            .collect();
        journal.tasks.retain(|t| {
            self.missions.contains(&t.mission)
                || self.linked.contains(&t.id)
                || about.contains(t.id.as_str())
        });
        for goal in goals.iter_mut() {
            if !self.missions.contains(&goal.mission) {
                goal.work.retain(|work| self.linked.contains(&work.task));
            }
        }
    }
}

pub(super) fn views(
    tx: &Connection,
    asked: &[(String, String)],
    session: Option<&[Thread]>,
    viewer: Option<&str>,
) -> Result<(Vec<QuestionView>, Option<Vec<QuestionView>>)> {
    let all = conversation::views(tx, asked.iter().cloned(), viewer)?;
    let Some(visible) = session else {
        return Ok((all, None));
    };
    let own = asked.iter().cloned();
    let own = own.filter(|(_, thread)| visible.iter().any(|t| t.id == *thread));
    Ok((conversation::views(tx, own, viewer)?, Some(all)))
}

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

pub(super) fn goal_proposals(tx: &Connection, session: Option<&str>) -> Result<Vec<OwedReply>> {
    let owed = owed::goal_proposals(tx, session)?;
    #[cfg(test)]
    let owed = match WHOLE.get() {
        true => super::history::look(tx, session)?.owed_replies,
        false => owed,
    };
    let proposed = owed.into_iter().filter(|r| r.goal_proposal.is_some());
    Ok(proposed.collect())
}

pub(super) fn last_work(
    tx: &Connection,
    root: &Path,
    (session, first): (Option<&str>, bool),
    journal: &Journal,
    goals: &[board::Goal],
    visible: &[Thread],
    sessions: &[Session],
) -> Result<Value> {
    if !first {
        return Ok(Value::Null);
    }
    let seat = |journal: &Journal| worker::machines::seat(root, tx, journal, sessions);
    if session.is_none() {
        return Ok(json!(seat(journal)));
    }
    let mut own = Journal {
        schema: journal.schema,
        store: String::new(),
        observed_at: String::new(),
        missions: Vec::new(),
        tasks: journal.tasks.clone(),
        outcomes: Vec::new(),
        entries: Vec::new(),
    };
    keep_session(&mut own, visible);
    let accepted = goals.iter().filter_map(|goal| goal.pulse.last.as_ref());
    let accepted: Vec<_> = accepted.map(|last| &last.thread).collect();
    Ok(json!([seat(&own), accepted]))
}

pub(super) fn keep_session(journal: &mut Journal, visible: &[Thread]) {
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
