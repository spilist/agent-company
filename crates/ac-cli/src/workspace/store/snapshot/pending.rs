use crate::{
    journal::Journal,
    workspace::{Result, board, conversation, types::Thread},
};
use rusqlite::Connection;

pub(super) fn commander(tx: &Connection, journal: &Journal, threads: &[Thread]) -> Result<usize> {
    let questions: Vec<_> = conversation::questions(tx, threads, Some("commander"))?
        .into_iter()
        .filter(|q| q.state == board::generated::Asking::Yours)
        .collect();
    Ok(board::decisions(journal, threads, &questions).len())
}
