use super::{Observation, Selection, project, read, tag};
use crate::workspace::{Result, types::View};
use std::path::Path;

pub(in crate::workspace) fn conditional_snapshot(
    root: &Path,
    selection: Selection<'_>,
    view: &str,
    revision: Option<i64>,
    matches: impl FnOnce(&str) -> bool,
) -> Result<(String, Option<View>)> {
    read(root, |tx| {
        let observed = Observation::read(tx, root)?;
        let tag = format!("\"{}\"", tag(tx, root, view, revision, &observed)?);
        let body = if matches(&tag) {
            None
        } else {
            Some(project(tx, root, selection, observed, &mut |_| {})?)
        };
        Ok((tag, body))
    })
}
