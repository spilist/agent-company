use super::generated;
use super::{Comment, Frame, Wiki};
use std::collections::HashMap;

/// Marks each message against what its conversation's adopted knowledge and latest interpretation read.
pub fn mark(comments: &mut [Comment], frames: &[Frame], wiki: &Wiki) {
    let mut places = HashMap::<String, u64>::new();
    for comment in comments {
        let is_notice = matches!(
            comment.source_kind.as_str(),
            "report_notice" | "wait_notice" | "landing_review"
        );
        if is_notice {
            comment.mark = generated::Mark::Covered;
            continue;
        }
        let adopted = wiki
            .publications
            .iter()
            .find(|p| p.publication.thread == comment.thread && p.head)
            .map(|p| p.publication.basis.as_ref().map_or(0, |b| b.coverage.count));
        let interpreted = frames
            .iter()
            .rev()
            .find(|f| f.thread == comment.thread)
            .map(|f| f.basis.coverage.count);
        let place = places.entry(comment.thread.clone()).or_insert(0);
        comment.mark = generated::mark(adopted, interpreted, *place);
        *place += 1;
    }
}
