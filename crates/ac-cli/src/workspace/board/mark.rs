use super::generated::{self, Mark};
use super::{Comment, Frame, Wiki};
use crate::workspace::{Result, store::ScreenProgress};
use rusqlite::Connection;
use std::collections::HashMap;

fn is_notice(kind: &str) -> bool {
    matches!(kind, "report_notice" | "wait_notice" | "landing_review")
}

fn read(thread: &str, frames: &[Frame], wiki: &Wiki) -> (Option<u64>, Option<u64>) {
    let adopted = wiki
        .publications
        .iter()
        .find(|p| p.publication.thread == thread && p.head)
        .map(|p| p.publication.basis.as_ref().map_or(0, |b| b.coverage.count));
    let interpreted = frames
        .iter()
        .rev()
        .find(|f| f.thread == thread)
        .map(|f| f.basis.coverage.count);
    (adopted, interpreted)
}

/// Marks each message against what its conversation's adopted knowledge and latest interpretation read.
pub fn mark(comments: &mut [Comment], frames: &[Frame], wiki: &Wiki) {
    let mut places = HashMap::<String, u64>::new();
    for comment in comments {
        if is_notice(&comment.source_kind) {
            comment.mark = Mark::Covered;
            continue;
        }
        let (adopted, interpreted) = read(&comment.thread, frames, wiki);
        let place = places.entry(comment.thread.clone()).or_insert(0);
        comment.mark = generated::mark(adopted, interpreted, *place);
        *place += 1;
    }
}

pub fn mark_open(
    tx: &Connection,
    comments: &mut [Comment],
    frames: &[Frame],
    wiki: &Wiki,
    progress: Option<&mut ScreenProgress>,
) -> Result<()> {
    let Some((progress, thread)) = progress.and_then(|p| p.selected.clone().map(|id| (p, id)))
    else {
        return Ok(());
    };
    let (adopted, interpreted) = read(&thread, frames, wiki);
    let mut statement = tx.prepare(
        "SELECT id,coalesce(json_extract(source,'$.kind'),'') FROM workspace_comments
         WHERE thread=?1 ORDER BY sequence",
    )?;
    let mut rows = statement.query([&thread])?;
    let (mut marks, mut place) = (HashMap::<String, Mark>::new(), 0);
    while let Some(row) = rows.next()? {
        if is_notice(row.get_ref(1)?.as_str()?) {
            continue;
        }
        let id: String = row.get(0)?;
        match generated::mark(adopted, interpreted, place) {
            Mark::Covered => {}
            mark => {
                match mark {
                    Mark::Uncovered => progress.uncovered.push(id.clone()),
                    _ => progress.recent.push(id.clone()),
                }
                marks.insert(id, mark);
            }
        }
        place += 1;
    }
    for comment in comments.iter_mut().filter(|c| c.thread == thread) {
        comment.mark = marks.get(&comment.id).copied().unwrap_or(Mark::Covered);
    }
    Ok(())
}
