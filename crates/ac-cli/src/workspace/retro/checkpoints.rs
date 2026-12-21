use super::{COMMENT_CURSOR, JOURNAL_CURSOR, REQUEST_CURSOR, Result, store};
use rusqlite::{Connection, OptionalExtension};

pub(super) struct Checkpoints {
    pub(super) journal: Option<i64>,
    pub(super) request: Option<i64>,
    pub(super) comment: Option<i64>,
}

impl Checkpoints {
    pub(super) fn read(db: &Connection) -> Result<Self> {
        let cursor = |key: &str| -> Result<Option<i64>> {
            Ok(db
                .query_row(
                    "SELECT value FROM workspace_settings WHERE key=?1",
                    [key],
                    |r| r.get(0),
                )
                .optional()?)
        };
        let journal = cursor(JOURNAL_CURSOR)?;
        let request = cursor(REQUEST_CURSOR)?;
        let saved_comment = cursor(COMMENT_CURSOR)?;
        let body: Option<i64> = db.query_row(
            "SELECT max(c.sequence) FROM workspace_retros r JOIN workspace_comments c ON c.id=r.id||'-body'",
            [],
            |r| r.get(0),
        )?;
        let comment = match (saved_comment, body) {
            (Some(saved), Some(body)) => Some(saved.max(body)),
            (saved, body) => saved.or(body),
        };
        Ok(Self {
            journal,
            request,
            comment,
        })
    }

    pub(super) fn legacy(&self) -> bool {
        self.journal.is_none() || self.request.is_none() || self.comment.is_none()
    }
}

pub(super) fn save_cursors(tx: &Connection) -> Result<()> {
    for (key, table) in [
        (JOURNAL_CURSOR, "journal"),
        (REQUEST_CURSOR, "workspace_requests"),
        (COMMENT_CURSOR, "workspace_comments"),
    ] {
        let sequence: i64 = tx.query_row(
            &format!("SELECT coalesce(max(sequence),0) FROM {table}"),
            [],
            |r| r.get(0),
        )?;
        store(tx, key, sequence.try_into()?)?;
    }
    Ok(())
}
