use super::generated::{self, Mark};
use super::{Comment, Frame, Wiki};
use crate::workspace::store::ScreenProgress;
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
pub fn mark(
    comments: &mut [Comment],
    frames: &[Frame],
    wiki: &Wiki,
    messages: Option<&HashMap<String, Vec<String>>>,
    progress: Option<&mut ScreenProgress>,
) {
    let mut places = HashMap::<String, u64>::new();
    for comment in comments {
        if is_notice(&comment.source_kind) {
            comment.mark = Mark::Covered;
            continue;
        }
        let (adopted, interpreted) = read(&comment.thread, frames, wiki);
        let counted = places.entry(comment.thread.clone()).or_insert(0);
        let whole = messages.and_then(|rows| rows.get(&comment.thread));
        let place = whole.and_then(|ids| ids.iter().position(|id| *id == comment.id));
        let place = place.map_or(*counted, |place| place as u64);
        comment.mark = generated::mark(adopted, interpreted, place);
        *counted += 1;
    }
    let Some(progress) = progress else { return };
    let Some(thread) = &progress.selected else {
        return;
    };
    let (adopted, interpreted) = read(thread, frames, wiki);
    let ids = messages.and_then(|rows| rows.get(thread));
    for (place, id) in ids.into_iter().flatten().enumerate() {
        match generated::mark(adopted, interpreted, place as u64) {
            Mark::Covered => {}
            Mark::Uncovered => progress.uncovered.push(id.clone()),
            _ => progress.recent.push(id.clone()),
        }
    }
}
