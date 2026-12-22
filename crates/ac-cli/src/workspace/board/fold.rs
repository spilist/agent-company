use super::super::drafts::generated as compose;
use super::*;
use crate::journal::generated::Phase;
use crate::journal::types::Task;
use rusqlite::Connection;
use std::collections::HashMap;

pub(super) struct Seen {
    saved: HashMap<String, (Option<String>, i64)>,
    amended: HashMap<String, String>,
    cancelled: HashMap<String, String>,
}

pub(super) fn latest_sequences(db: &Connection) -> Result<HashMap<String, i64>> {
    let rows = db
        .prepare_cached("SELECT thread,MAX(sequence) FROM workspace_comments GROUP BY thread")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

impl Seen {
    pub(super) fn load(db: &Connection, commander: bool) -> Result<Self> {
        if !commander {
            return Ok(Self {
                saved: HashMap::new(),
                amended: HashMap::new(),
                cancelled: HashMap::new(),
            });
        }
        let saved = db
            .prepare("SELECT thread,digest,revision FROM workspace_conversation_folds")?
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    (row.get::<_, Option<String>>(1)?, row.get::<_, i64>(2)?),
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let amended = db
            .prepare("SELECT c.thread, MAX(a.recorded_at) FROM workspace_amendments a JOIN workspace_comments c ON c.id=a.comment GROUP BY c.thread")?
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let cancelled = db
            .prepare("SELECT json_extract(request,'$.command.task'), json_extract(receipt,'$.recorded_at') FROM workspace_requests WHERE json_extract(request,'$.command.operation')='cancel' AND json_extract(request,'$.command.task') IS NOT NULL ORDER BY sequence")?
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Self {
            saved,
            amended,
            cancelled,
        })
    }

    pub(super) fn revision(&self, thread: &str) -> Option<i64> {
        self.saved.get(thread).map(|(_, revision)| *revision)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn done(
        &self,
        commander: bool,
        thread: &str,
        coverage: &str,
        finished: bool,
        share: bool,
        task: Option<&Task>,
        comments: &[Comment],
        facts: Option<&crate::workspace::store::CommentFacts>,
    ) -> Option<bool> {
        if !commander {
            return None;
        }
        let same = match self.saved.get(thread) {
            Some((Some(digest), _)) => digest == coverage,
            _ => {
                let finish = task.and_then(|t| match t.state.phase {
                    Phase::Accepted => t
                        .assessments
                        .last()
                        .map(|a| a.recorded_at.clone())
                        .or_else(|| t.reports.last().map(|r| r.recorded_at.clone())),
                    Phase::Cancelled => self.cancelled.get(&t.id).cloned(),
                    _ => None,
                });
                let ordinary = comments.iter().filter(|c| {
                    c.thread == thread
                        && !c.landing_review
                        && !matches!(
                            c.source_kind.as_str(),
                            "report_notice" | "wait_notice" | "landing_review"
                        )
                });
                let last = match facts {
                    Some(facts) => facts.said_at.as_deref(),
                    None => ordinary.map(|c| c.recorded_at.as_str()).max(),
                };
                let changed = self
                    .amended
                    .get(thread)
                    .zip(finish.as_ref())
                    .is_some_and(|(at, done_at)| at > done_at);
                !changed
                    && last
                        .zip(finish.as_deref())
                        .is_none_or(|(at, done_at)| at <= done_at)
            }
        };
        Some(compose::folded(finished && !share, same))
    }
}
