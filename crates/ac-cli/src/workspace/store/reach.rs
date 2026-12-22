//! The rows a narrow answer needs: the first screen, or one board with one open conversation.
//! Every selection here may take a row too many and never one too few; the same projection and
//! the same cuts as the whole board then decide what is shown.
use super::{Result, Value};
use crate::journal::{self, generated::Phase, types::Journal};
use crate::workspace::{
    board::{self, generated as rules},
    delivery::generated as delivery,
    repositories::{generated as repository, placement::Placement},
    types::{Attention, Frame, Target, Thread},
};
use rusqlite::Connection;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub(super) struct Reach<'a> {
    pub scope: Option<&'a str>,
    pub selected: Option<&'a str>,
}

/// Every task and mission without its long texts; `detail` names the goals and tasks read whole.
pub(super) fn journal(
    db: &Connection,
    root: &std::path::Path,
    requirements: bool,
    detail: impl Fn(&journal::types::Task) -> bool,
) -> Result<Journal> {
    let mut tasks: Vec<journal::types::Task> = Vec::new();
    let mut rows = db.prepare(
        "SELECT document,requirements FROM workspace_briefs WHERE kind='task' ORDER BY id",
    )?;
    let mut rows = rows.query([])?;
    while let Some(row) = rows.next()? {
        let mut task: journal::types::Task = serde_json::from_str(row.get_ref(0)?.as_str()?)?;
        if detail(&task) {
            task = journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", &task.id)?;
        } else if (requirements || task.state.phase == Phase::Ready)
            && let Some(last) = task.revisions.last_mut()
        {
            last.requirements = row.get(1)?;
        }
        tasks.push(task);
    }
    let missions = journal::store::query(
        db,
        "SELECT document FROM workspace_briefs WHERE kind='mission' ORDER BY id",
        [],
    )?;
    let outcomes = journal::outcomes::query(db, None)?;
    let mut journal = journal::store::current_with(db, root, tasks, missions, outcomes)?;
    super::history::enrich(db, &mut journal)?;
    Ok(journal)
}

/// Questions that are unsettled, belong to one of these conversations, touch one of these tasks,
/// or were replaced by one that is kept; in the order they were asked.
pub(super) fn questions(
    db: &Connection,
    threads: &HashSet<&str>,
    tasks: &HashSet<&str>,
) -> Result<Vec<(String, String)>> {
    struct Row {
        id: String,
        thread: String,
        supersedes: Option<String>,
        kept: bool,
    }
    let mut rows = db
        .prepare(
            "SELECT q.id,q.thread,q.supersedes,json_extract(q.document,'$.affects'),
                    json_extract(q.document,'$.withdrawal') IS NULL
                    AND NOT EXISTS(SELECT 1 FROM workspace_answers a WHERE a.question=q.id)
             FROM workspace_questions q ORDER BY q.sequence",
        )?
        .query_map([], |r| {
            Ok((
                Row {
                    id: r.get(0)?,
                    thread: r.get(1)?,
                    supersedes: r.get(2)?,
                    kept: r.get(4)?,
                },
                r.get::<_, Option<String>>(3)?,
            ))
        })?
        .map(|row| {
            let (mut row, affects) = row?;
            let affects: Vec<Target> = affects
                .map(|text| serde_json::from_str(&text))
                .transpose()?
                .unwrap_or_default();
            row.kept |= threads.contains(row.thread.as_str())
                || tasks.contains(row.thread.as_str())
                || affects
                    .iter()
                    .any(|t| matches!(t, Target::Task { id } if tasks.contains(id.as_str())));
            Ok(row)
        })
        .collect::<Result<Vec<_>>>()?;
    let mut replaced = HashSet::new();
    for row in rows.iter_mut().rev() {
        row.kept |= replaced.contains(&row.id);
        if row.kept {
            replaced.extend(row.supersedes.clone());
        }
    }
    rows.retain(|row| row.kept);
    Ok(rows.into_iter().map(|row| (row.id, row.thread)).collect())
}

/// Each conversation's mission: its target, or the mission of the task it is about.
pub(super) fn goals_of<'a>(
    journal: &'a Journal,
    threads: &'a [Thread],
) -> HashMap<&'a str, &'a str> {
    let missions: HashSet<_> = journal.missions.iter().map(|m| m.id.as_str()).collect();
    let tasks: HashMap<_, _> = journal
        .tasks
        .iter()
        .map(|t| (t.id.as_str(), t.mission.as_str()))
        .collect();
    threads
        .iter()
        .filter_map(|thread| {
            let id = match &thread.target {
                Target::Task { id } | Target::Mission { id } => id.as_str(),
                _ => return None,
            };
            let goal = missions.get(id).or_else(|| tasks.get(id))?;
            Some((thread.id.as_str(), *goal))
        })
        .collect()
}

impl Reach<'_> {
    /// The goals drawn whole on this board.
    pub(super) fn missions(
        &self,
        db: &Connection,
        placements: &HashMap<String, Placement>,
        selected: Option<&Target>,
    ) -> Result<HashSet<String>> {
        let mut found: HashSet<String> = self.mission().map(str::to_owned).into_iter().collect();
        if let Some(Target::Mission { id }) = selected {
            found.insert(id.clone());
        }
        if let Some(scope) = self.scope.filter(|scope| scope.starts_with("area:")) {
            let mut rows = db.prepare(
                "SELECT id,json_extract(document,'$.repository') FROM workspace_briefs WHERE kind='mission'",
            )?;
            let mut rows = rows.query([])?;
            while let Some(row) = rows.next()? {
                let mission: String = row.get(0)?;
                let slug = repository::repository_of(&None, &row.get(1)?);
                if placements
                    .get(&mission)
                    .is_some_and(|area| repository::area_key(&slug, &area.id) == scope)
                {
                    found.insert(mission);
                }
            }
        }
        Ok(found)
    }

    fn mission(&self) -> Option<&str> {
        self.scope.and_then(|scope| scope.strip_prefix("mission:"))
    }

    /// Whether this board or the open conversation shows it.
    pub(super) fn draws(&self, goal: Option<&str>, thread: &str) -> bool {
        self.selected == Some(thread)
            || self.scope == Some("other") && goal.is_none()
            || self.mission().is_some_and(|mission| goal == Some(mission))
    }

    /// Conversations that may need the viewer, are drawn on this board, or are named by a row
    /// that links to them. Another board's conversation stays (`scope_value`) for a question still
    /// open or outdated (`questions`), an interpretation raised to the commander (`frames`), a
    /// report to judge (`moving`) or a goal proposed to main (`named`).
    pub(super) fn threads(
        &self,
        db: &Connection,
        threads: &[Thread],
        goals: &HashMap<&str, &str>,
        (frames, questions): (&[Frame], &[(String, String)]),
        moving: &HashSet<&str>,
        named: &[Value],
    ) -> Result<HashSet<String>> {
        let mut names: BTreeSet<&str> = BTreeSet::new();
        for value in named {
            strings(value, &mut names);
        }
        let mut found: HashSet<String> =
            questions.iter().map(|(_, thread)| thread.clone()).collect();
        let mut raised = HashMap::new();
        for frame in frames {
            raised.insert(&frame.thread, frame.attention == Attention::Commander);
        }
        found.extend(
            raised
                .into_iter()
                .filter(|row| row.1)
                .map(|row| row.0.clone()),
        );
        found.extend(journal::store::texts(
            db,
            "SELECT DISTINCT thread FROM workspace_publications",
        )?);
        for thread in threads {
            let drawn = self.draws(goals.get(thread.id.as_str()).copied(), &thread.id);
            let task = match &thread.target {
                Target::Task { id } => Some(id.as_str()),
                _ => None,
            };
            if drawn
                || names.contains(thread.id.as_str())
                || task.is_some_and(|id| moving.contains(id) || names.contains(id))
            {
                found.insert(thread.id.clone());
            }
        }
        Ok(found)
    }
}

fn strings<'a>(value: &'a Value, into: &mut BTreeSet<&'a str>) {
    match value {
        Value::String(text) => {
            into.insert(text);
        }
        Value::Array(rows) => rows.iter().for_each(|row| strings(row, into)),
        Value::Object(rows) => rows.values().for_each(|row| strings(row, into)),
        _ => {}
    }
}

/// Tasks whose report nobody judged yet, and those a stop may still put on Home.
pub(super) fn moving<'a>(
    journal: &'a Journal,
    delays: &BTreeMap<String, String>,
) -> HashSet<&'a str> {
    let moving = |task: &&journal::types::Task| match task.state.phase {
        Phase::Reported | Phase::Running => true,
        Phase::Ready => delays.contains_key(&task.id),
        _ => false,
    };
    let tasks = journal.tasks.iter().filter(moving);
    tasks.map(|t| t.id.as_str()).collect()
}

/// Who holds running work: a message waiting for them decides whether their stop is told.
pub(super) fn owners(journal: &Journal) -> HashSet<&str> {
    let running = journal
        .tasks
        .iter()
        .filter(|t| t.state.phase == Phase::Running);
    running
        .filter_map(|t| {
            t.sorties
                .iter()
                .find(|s| t.current_sortie.as_ref() == Some(&s.id))
        })
        .map(|s| s.owner.as_str())
        .collect()
}

/// The first message a reader sees in a conversation, without the notices kept from its opener.
pub(super) fn opening(
    db: &Connection,
    viewer: Option<&str>,
    thread: &str,
) -> Result<Option<String>> {
    let mut statement = db.prepare_cached(
        "SELECT id,actor,coalesce(json_extract(source,'$.kind'),'') FROM workspace_comments
         WHERE thread=?1 ORDER BY sequence",
    )?;
    let mut rows = statement.query([thread])?;
    let mut held: Option<String> = None;
    let mut first: Option<String> = None;
    while let Some(row) = rows.next()? {
        let (id, actor, kind): (String, String, String) = (row.get(0)?, row.get(1)?, row.get(2)?);
        if kind == "landing_review" {
            continue;
        }
        let droppable = super::task_view::is_dropped(viewer, true, &actor, &id);
        match droppable {
            true => held = held.or(Some(id)),
            false => first = first.or(Some(id)),
        }
        if held.is_none() {
            return Ok(first);
        }
        if actor != "controller" && !delivery::notice_kind(&kind) {
            return Ok(if actor == "commander" { first } else { held });
        }
    }
    Ok(held)
}

/// The titles of every conversation and task, for the links to boards this answer leaves out.
pub(super) fn labels(
    db: &Connection,
    viewer: Option<&str>,
    journal: &Journal,
    threads: &[Thread],
    frames: &[Frame],
    boards: &board::Boards,
) -> Result<Value> {
    let mut place = HashMap::new();
    for board in &boards.list {
        for id in &board.threads {
            place.entry(id.as_str()).or_insert(board.key.as_str());
        }
    }
    let titles: HashMap<_, _> = frames.iter().map(|f| (&f.thread, &f.title)).collect();
    let (mut open, mut rows) = (HashSet::new(), Vec::new());
    for thread in threads {
        let task = match &thread.target {
            Target::Task { id } => Some(id),
            _ => None,
        };
        let title = match titles.get(&thread.id) {
            Some(title) => (*title).clone(),
            None if task == Some(&thread.id) => {
                open.insert(thread.id.as_str());
                continue;
            }
            None => match opening(db, viewer, &thread.id)? {
                Some(id) => {
                    let body = super::comments::body(db, &id)?;
                    let words: Vec<&str> = body.split_whitespace().collect();
                    words.join(" ").chars().take(95).collect()
                }
                None => String::new(),
            },
        };
        let mut row = json!({"id": thread.id, "title": title});
        if let Some(board) = place.get(thread.id.as_str()) {
            row["board"] = json!(board);
        }
        if let Some(task) = task {
            row["task"] = json!(task);
        }
        rows.push(row);
    }
    let tasks: Vec<Value> = journal
        .tasks
        .iter()
        .map(|task| {
            let title = task.revisions.last().map(|last| &last.title);
            let mut row = json!({"id": task.id, "mission": task.mission, "title": title});
            if open.contains(task.id.as_str()) {
                row["open"] = Value::Bool(true);
            }
            row
        })
        .collect();
    Ok(json!({"threads": rows, "tasks": tasks}))
}

/// Unfinished tasks: a wait, a hold or a check may turn on any question about them.
pub(super) fn unfinished(journal: &Journal) -> HashSet<&str> {
    let tasks = journal.tasks.iter();
    tasks
        .filter(|t| !rules::finished(t.state.phase))
        .map(|t| t.id.as_str())
        .collect()
}
