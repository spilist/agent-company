use super::Goal;
use crate::journal::{Journal, generated::Phase};
use crate::workspace::worker::outcome::Episode;
use crate::workspace::{
    promises,
    types::{Target, Thread},
};

pub(super) const NO_REVIEWER: &str =
    "Waiting for a designated reviewer with current assessment authority";
pub const UNKNOWN: &str = "Unknown · ";

pub fn stops<'a, C>(
    db: &rusqlite::Connection,
    works: impl Iterator<Item = &'a mut super::GoalWork>,
    threads: &[Thread<C>],
    journal: &Journal,
    asked: &[super::QuestionView],
    delivery: &crate::workspace::delivery::Projection,
) -> super::Result<()> {
    for work in works {
        if work.undecided {
            match super::resumer::deciding(&work.task, asked, threads) {
                Some(q) if q.state == super::generated::Asking::Stale => {
                    work.why = Some("The question no longer fits and must be asked again".into());
                }
                Some(q) => work.asked = Some(super::PendingAnswer::of(&q.question)),
                None => {}
            }
            continue;
        }
        if work.held {
            let paused = threads.iter().find(|t| {
                crate::workspace::threads::own_task(t) == Some(&work.task) && t.hold_seconds > 0
            });
            if let Some(thread) = paused {
                work.why = crate::workspace::threads::hold_detail(db, &thread.id)?
                    .map(|(reason, by)| format!("{reason} · {by}"));
                work.stopped = db.query_row(
                    "SELECT json_extract(document,'$.recorded_at') FROM workspace_holds WHERE thread=?1",
                    [&thread.id],
                    |r| r.get(0),
                )?;
            } else if work.phase == Phase::Reported {
                (work.why, work.stopped) = held_report(db, asked, journal, &work.task)?.unzip();
            }
        } else if let Some(start) = &work.start {
            work.stopped = start.since.clone();
        } else if work.phase == Phase::Running {
            (work.why, work.stopped) = match running_stop(db, work, journal, delivery)? {
                Some((why, at)) => (Some(why), at),
                None => (None, None),
            };
        }
    }
    Ok(())
}

pub(in crate::workspace) fn told(seen: &crate::workspace::delivery::Observation) -> Option<String> {
    use crate::workspace::delivery::generated::Receiver;
    match seen.receiver {
        Receiver::Question => Some("its terminal has a question open".to_owned()),
        Receiver::Unanswered => Some(format!(
            "{UNKNOWN}Overlord did not answer, so whether it still runs cannot be read"
        )),
        Receiver::Ambiguous => Some(seen.label.trim_start_matches("Waiting: ").to_owned()),
        _ => None,
    }
}

fn running_stop(
    db: &rusqlite::Connection,
    work: &super::GoalWork,
    journal: &Journal,
    delivery: &crate::workspace::delivery::Projection,
) -> super::Result<Option<(String, Option<String>)>> {
    use rusqlite::OptionalExtension;
    let task = journal.tasks.iter().find(|t| t.id == work.task);
    let Some(sortie) = task.and_then(|t| {
        let sortie = t.current_sortie.as_ref()?;
        t.sorties.iter().find(|s| &s.id == sortie)
    }) else {
        return Ok(None);
    };
    let owner = &sortie.owner;
    let observed_now = delivery.pending.iter().any(|p| {
        &p.session == owner
            && p.count > 0
            && p.due_at
                .as_ref()
                .is_none_or(|due| *due <= journal.observed_at)
    });
    let started = crate::workspace::delivery::started(db)?;
    let receiver = delivery
        .receivers
        .iter()
        .find(|r| observed_now && &r.session == owner && r.observed_at.as_str() >= started);
    let stop = receiver.and_then(told);
    if let Some(stop) = stop {
        return Ok(Some((stop, None)));
    }
    let Some((key, finished)) = Episode::notice(db, &work.task, &sortie.id)? else {
        return Ok(None);
    };
    let notice: Option<(String, String)> = db
        .query_row(
            "SELECT body,recorded_at FROM workspace_comments WHERE thread=?1 AND id=?2",
            [&work.task, &key],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    Ok(notice.map(|(body, at)| {
        let now = journal.observed_at.as_str().into();
        let ago = crate::workspace::board_time::waited(&at.into(), &now);
        let prefix = format!("Task {} worker ", work.task);
        let event = body.strip_prefix(&prefix).unwrap_or(&body);
        let stopped = i64::try_from(finished / 1000).ok();
        let stopped = stopped.and_then(crate::workspace::task_time::stamp);
        (format!("last notice {ago} ago · {event}"), stopped)
    }))
}

fn held_report(
    db: &rusqlite::Connection,
    asked: &[super::QuestionView],
    journal: &Journal,
    task: &str,
) -> super::Result<Option<(String, String)>> {
    use rusqlite::OptionalExtension;
    let record = journal.tasks.iter().find(|t| t.id == task);
    let Some(report) = record.and_then(|t| t.latest_report.as_deref()) else {
        return Ok(None);
    };
    let Some(wait) = super::recorded_wait(db, asked, task, report)? else {
        return Ok(None);
    };
    let who = wait["respondent"].as_str().unwrap_or_default();
    let Some(answer) = wait["answer"].as_str() else {
        let question = asked
            .iter()
            .find(|q| wait["question"] == q.question.id.as_str());
        return Ok(question.map(|q| match &q.question.withdrawal {
            Some(w) => (
                format!("{} withdrew the question: {}", w.actor, w.reason),
                w.recorded_at.clone(),
            ),
            None => {
                let asked = format!("{who} has not answered: {}", q.question.body);
                (asked, q.question.recorded_at.clone())
            }
        }));
    };
    Ok(db
        .query_row(
            "SELECT body,recorded_at FROM workspace_comments WHERE id=?1",
            [answer],
            |r| Ok((r.get::<_, String>(0)?, r.get(1)?)),
        )
        .optional()?
        .map(|(body, at)| (format!("{who} answered: {body}"), at)))
}

pub fn requests(
    db: &rusqlite::Connection,
    threads: &[Thread],
    (goals, journal, interpretations): (&[Goal], &Journal, &[serde_json::Value]),
    questions: &[super::QuestionView],
) -> super::Result<Vec<String>> {
    use rusqlite::OptionalExtension;
    crate::workspace::delivery::main_history::ensure_binds(db)?;
    let mut said = db.prepare(
        "WITH said AS (SELECT c.id,max(c.recorded_at,coalesce((SELECT max(a.recorded_at)
             FROM workspace_amendments a WHERE a.comment=c.id),'')) AS at
             FROM workspace_comments c WHERE c.thread=?1 AND c.actor='commander'
             AND NOT (c.thread GLOB 'terminal-thread-*' AND c.id GLOB 'terminal-*')
             AND NOT EXISTS(SELECT 1 FROM workspace_answers a
                 JOIN workspace_questions q ON q.id=a.question
                 JOIN json_each(q.document,'$.options') choice ON choice.value=trim(c.body)
                 JOIN workspace_requests r ON r.key=c.id
                 WHERE a.id=c.id AND coalesce(json_array_length(r.request,'$.command.images'),0)=0)
             ORDER BY at DESC LIMIT 1)
         SELECT at,(SELECT json_group_array(CASE o.kind WHEN 'work' THEN o.kind ELSE o.reason END)
             FROM workspace_message_outcomes o
             JOIN workspace_requests r ON r.key=o.id
             JOIN main_binds b ON b.session=json_extract(r.request,'$.actor')
                 AND b.sequence<r.sequence AND r.sequence<b.until
             WHERE o.source=said.id AND json_extract(r.receipt,'$.recorded_at')>said.at) FROM said",
    )?;
    let works = goals.iter().flat_map(|goal| &goal.work);
    let by_task = works.map(|work| (&work.task, work)).collect();
    let made = super::derived::Index::new(interpretations, journal);
    let mut found = Vec::new();
    for thread in threads.iter().rev() {
        let id = &thread.id;
        let asked =
            |q: &super::QuestionView| q.current && q.answer.is_none() && &q.question.thread == id;
        if matches!(thread.target, Target::Task { .. }) || questions.iter().any(asked) {
            continue;
        }
        let latest: Option<(String, String)> = said
            .query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let Some((at, given)) = latest else { continue };
        let given: Vec<Option<String>> = serde_json::from_str(&given)?;
        let settled = |reason: &Option<String>| promises::reasoned(reason.as_deref());
        let unworked = !given.iter().any(settled)
            && made
                .of(id, &by_task)
                .iter()
                .all(|d| d.interpretation.at.as_ref().is_none_or(|made| *made < at));
        if unworked {
            found.push(id.clone());
        }
    }
    Ok(found)
}
