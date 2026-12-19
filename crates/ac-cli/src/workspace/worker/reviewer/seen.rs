use super::{Result, check::Args, client};
use crate::storage;
use serde_json::Value;

/// What one read of a thread comment showed. Only `Body` and `Absent` are evidence; a read that
/// failed says nothing about the comment, so it is never treated as a change.
pub(super) enum Seen {
    Body(String),
    Absent,
    Unreadable,
}

/// One read source for a replay: the local workspace journal, or one `state` snapshot fetched
/// from the endpoint that took the posts (a peer holds no journal).
pub(super) struct Reader<'a> {
    args: &'a Args,
    remote: Option<Result<Value>>,
}

impl<'a> Reader<'a> {
    pub(super) fn open(args: &'a Args) -> Self {
        let remote =
            (!local_journal(args)).then(|| client::call(&args.endpoint, &args.key, "state", None));
        Reader { args, remote }
    }

    pub(super) fn seen(&self, id: &str) -> Seen {
        let args = self.args;
        let Some(remote) = &self.remote else {
            return local(args, id);
        };
        let Some(comments) = remote
            .as_ref()
            .ok()
            .and_then(|view| view["comments"].as_array())
        else {
            return Seen::Unreadable;
        };
        match comments
            .iter()
            .find(|comment| comment["id"] == id && comment["thread"] == args.thread.as_str())
        {
            // An amended comment serves the amendment as `body`; the post is the original.
            Some(comment) => comment["amended"]["original"]
                .as_str()
                .or_else(|| comment["body"].as_str())
                .map_or(Seen::Unreadable, |body| Seen::Body(body.to_owned())),
            None => Seen::Absent,
        }
    }
}

fn local(args: &Args, id: &str) -> Seen {
    let Ok(db) = storage::read_database(&args.store.join("journal.sqlite3")) else {
        return Seen::Unreadable;
    };
    match db.query_row(
        "SELECT body FROM workspace_comments WHERE id=?1 AND thread=?2",
        rusqlite::params![id, args.thread],
        |row| row.get::<_, String>(0),
    ) {
        Ok(body) => Seen::Body(body),
        Err(rusqlite::Error::QueryReturnedNoRows) => Seen::Absent,
        Err(_) => Seen::Unreadable,
    }
}

pub(super) fn local_journal(args: &Args) -> bool {
    args.store.join("journal.sqlite3").exists()
}
