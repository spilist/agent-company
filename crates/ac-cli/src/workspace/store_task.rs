use super::*;

pub(super) fn session_exists(db: &Connection, id: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_sessions WHERE id=?1)",
        [id],
        |row| row.get(0),
    )?)
}

pub(super) fn thread_ids<C>(
    every: &[Thread<C>],
    interpretations: &[Value],
    journal: &journal::Journal,
    task: &str,
) -> Vec<String> {
    let mut ids: Vec<String> = every
        .iter()
        .filter(|thread| matches!(&thread.target, Target::Task { id } if id == task))
        .map(|thread| thread.id.clone())
        .collect();
    ids.extend(
        interpretations
            .iter()
            .filter(|interpretation| interpretation["object"] == task)
            .filter_map(|interpretation| interpretation["thread"].as_str().map(str::to_owned)),
    );
    ids.extend(
        journal
            .tasks
            .iter()
            .filter(|row| row.id == task)
            .filter_map(|row| row.reference.as_deref())
            .filter_map(|reference| reference.strip_prefix("ac:thread:"))
            .map(str::to_owned),
    );
    ids.sort();
    ids.dedup();
    ids
}

pub(in crate::workspace) fn reviewers(
    grants: &[GrantView],
    commissions: &[CommissionView],
    journal: &journal::Journal,
    mains: &crate::workspace::lifecycle::Mains,
) -> std::collections::HashMap<String, String> {
    let mut reviewers = std::collections::HashMap::new();
    for task in &journal.tasks {
        if task.state.phase != journal::generated::Phase::Reported {
            continue;
        }
        let who = mains.judge(task);
        if mains.may_judge(&who, task)
            && crate::workspace::authority::may(
                grants,
                commissions,
                &who,
                &task.id,
                crate::workspace::types::Capability::Assess,
            )
        {
            reviewers.insert(task.id.clone(), who);
        }
    }
    reviewers
}

pub(super) fn judged_threads<C>(
    every: &[Thread<C>],
    interpretations: &[Value],
    journal: &journal::Journal,
    session: Option<&str>,
    reviewers: &std::collections::HashMap<String, String>,
) -> Vec<String> {
    let Some(session) = session else {
        return Vec::new();
    };
    reviewers
        .iter()
        .filter(|(_, who)| who.as_str() == session)
        .flat_map(|(id, _)| thread_ids(every, interpretations, journal, id))
        .collect()
}

pub(super) fn visible_threads<C: Clone>(
    every: &[Thread<C>],
    session: Option<&str>,
    ids: Option<&[String]>,
    judged: &[String],
) -> Vec<Thread<C>> {
    every
        .iter()
        .filter(|thread| {
            ids.map_or_else(
                || {
                    session.is_none_or(|s| thread.session.as_deref() == Some(s))
                        || judged.contains(&thread.id)
                },
                |ids| ids.contains(&thread.id),
            )
        })
        .cloned()
        .collect()
}

pub(super) fn questions<C>(
    tx: &Connection,
    every: &[Thread<C>],
    threads: &[Thread<C>],
    viewer: Option<&str>,
    thread_ids: Option<&[String]>,
    task: Option<&str>,
) -> Result<Vec<QuestionView>> {
    let Some(task) = task else {
        return crate::workspace::conversation::questions(tx, threads, viewer);
    };
    let mut questions = crate::workspace::conversation::questions(tx, every, viewer)?;
    let thread_ids = thread_ids.unwrap();
    questions.retain(|question| {
        thread_ids.contains(&question.question.thread)
            || question
                .question
                .affects
                .iter()
                .any(|target| matches!(target, Target::Task { id } if id == task))
    });
    Ok(questions)
}

pub(super) fn owed_replies(history: &mut History, thread_ids: Option<&[String]>) {
    if let Some(ids) = thread_ids {
        history
            .owed_replies
            .retain(|reply| ids.contains(&reply.thread));
    }
}

pub(super) fn delivery(view: &mut crate::workspace::delivery::Projection, thread_ids: &[String]) {
    view.attempts
        .retain(|attempt| thread_ids.contains(&attempt.delivery.thread));
    view.pending
        .retain(|pending| thread_ids.contains(&pending.thread));
}

/// A task read rebuilds only its own opening words; sibling work opened from the same
/// conversation would otherwise reconstruct every older source it saw.
pub(super) fn history_sources(interpretations: &[Value], task: Option<&str>) -> Vec<Value> {
    let keep = |row: &&Value| task.is_none_or(|t| row["kind"] != "work" || row["object"] == t);
    interpretations.iter().filter(keep).cloned().collect()
}

#[derive(Clone, Default)]
pub(in crate::workspace) struct CommentFacts {
    pub spoken: bool,
    pub opened_by_commander: bool,
    pub said_at: Option<String>,
}

pub(super) type Facts = std::collections::HashMap<String, CommentFacts>;

pub(super) struct Said {
    pub facts: Facts,
    pub messages: std::collections::HashMap<String, Vec<String>>,
    pub landing: std::collections::HashSet<String>,
}

impl Said {
    pub fn ordinary(&self, viewer: Option<&str>, thread: &str, actor: &str, id: &str) -> bool {
        let row = self.facts.get(thread);
        !self.landing.contains(id)
            && !is_dropped(
                viewer,
                row.is_some_and(|r| r.opened_by_commander),
                actor,
                id,
            )
    }
}

pub(super) fn is_dropped(viewer: Option<&str>, opened: bool, actor: &str, id: &str) -> bool {
    viewer == Some("commander")
        && opened
        && actor == "controller"
        && (id.starts_with("premortem-") || id.starts_with("duty-occurrence-"))
}

pub(super) fn comment_facts(
    tx: &rusqlite::Connection,
    threads: &[crate::workspace::types::Thread],
    viewer: Option<&str>,
) -> Result<Said> {
    use std::collections::HashMap;
    let mut landing = std::collections::HashSet::new();
    let visible: std::collections::HashSet<&str> =
        threads.iter().map(|thread| thread.id.as_str()).collect();
    let mut facts: HashMap<String, CommentFacts> = HashMap::new();
    let mut first: HashMap<String, String> = HashMap::new();
    let mut messages: Vec<(String, String, String, String)> = Vec::new();
    let mut statement = tx.prepare(
        "SELECT thread,actor,coalesce(json_extract(source,'$.kind'),''),id,recorded_at FROM workspace_comments
         WHERE thread IN (SELECT value FROM json_each(?1)) ORDER BY thread,sequence",
    )?;
    let mut rows = statement.query([serde_json::to_string(&visible)?])?;
    while let Some(row) = rows.next()? {
        let thread: String = row.get(0)?;
        if !visible.contains(thread.as_str()) {
            continue;
        }
        let actor: String = row.get(1)?;
        let kind: String = row.get(2)?;
        if kind == "landing_review" {
            landing.insert(row.get(3)?);
        }
        let entry = facts.entry(thread.clone()).or_default();
        if actor == "commander" {
            entry.spoken = true;
        }
        if matches!(
            kind.as_str(),
            "report_notice" | "wait_notice" | "landing_review"
        ) {
            continue;
        }
        if actor != "controller" {
            first.entry(thread.clone()).or_insert(actor.clone());
        }
        messages.push((thread, actor, row.get::<_, String>(3)?, row.get(4)?));
    }
    for (thread, entry) in facts.iter_mut() {
        entry.opened_by_commander = first.get(thread).is_some_and(|actor| actor == "commander");
    }
    let mut kept: HashMap<String, Vec<String>> = HashMap::new();
    for (thread, actor, id, at) in messages {
        let entry = facts.entry(thread.clone()).or_default();
        if !is_dropped(viewer, entry.opened_by_commander, &actor, &id) {
            entry.said_at = entry.said_at.take().max(Some(at));
            kept.entry(thread).or_default().push(id);
        }
    }
    Ok(Said {
        facts,
        messages: kept,
        landing,
    })
}

pub(super) fn drop_controller_notices(
    viewer: Option<&str>,
    comments: &mut Vec<Comment>,
    facts: Option<&Facts>,
) {
    if viewer != Some("commander") {
        return;
    }
    let opened: std::collections::HashSet<String> = match facts {
        Some(facts) => facts
            .iter()
            .filter_map(|(thread, row)| row.opened_by_commander.then_some(thread.clone()))
            .collect(),
        None => {
            let mut first: std::collections::HashMap<&str, &str> = std::collections::HashMap::new();
            for comment in comments.iter() {
                if comment.actor != "controller"
                    && !comment.landing_review
                    && !matches!(
                        comment.source_kind.as_str(),
                        "report_notice" | "wait_notice" | "landing_review"
                    )
                {
                    first
                        .entry(comment.thread.as_str())
                        .or_insert(comment.actor.as_str());
                }
            }
            first
                .into_iter()
                .filter_map(|(thread, actor)| (actor == "commander").then_some(thread.to_owned()))
                .collect()
        }
    };
    comments.retain(|c| !is_dropped(viewer, opened.contains(&c.thread), &c.actor, &c.id));
}
