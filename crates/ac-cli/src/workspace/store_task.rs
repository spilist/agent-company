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

pub(super) fn reviewers(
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
            && crate::workspace::authority::may_assess(grants, commissions, &who, &task.id)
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

pub(in crate::workspace) fn thread_comments(
    root: &Path,
    viewer: &str,
    thread: &str,
) -> Result<Value> {
    journal::store::validate_key(thread)?;
    super::snapshot::read(root, |tx| {
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM workspace_threads WHERE id=?1)",
            [thread],
            |row| row.get(0),
        )?;
        if !exists {
            return Err(format!("No thread {thread} is visible in this workspace").into());
        }
        let mut comments = comments_for(tx, &[thread])?;
        drop_controller_notices(Some(viewer), &mut comments);
        Ok(json!({"thread": thread, "comments": comments}))
    })
}

pub(super) fn drop_controller_notices(viewer: Option<&str>, comments: &mut Vec<Comment>) {
    if viewer != Some("commander") {
        return;
    }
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
    let opened: std::collections::HashSet<String> = first
        .into_iter()
        .filter_map(|(thread, actor)| (actor == "commander").then_some(thread.to_owned()))
        .collect();
    comments.retain(|c| {
        !(c.actor == "controller"
            && (c.id.starts_with("premortem-") || c.id.starts_with("duty-occurrence-"))
            && opened.contains(&c.thread))
    });
}
