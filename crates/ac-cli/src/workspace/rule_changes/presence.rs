use std::path::Path;

use super::git;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Side {
    Base,
    Commit,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Consumer {
    pub(super) path: String,
    pub(super) base: bool,
    pub(super) commit: bool,
}

impl Consumer {
    pub(super) fn present(&self, side: Side) -> bool {
        match side {
            Side::Base => self.base,
            Side::Commit => self.commit,
        }
    }
}

pub(super) fn revision_files(
    repo: &Path,
    revision: &str,
) -> super::super::Result<std::collections::BTreeSet<String>> {
    Ok(
        git(repo, &["ls-tree", "-r", "--name-only", "-z", revision])?
            .split('\0')
            .filter(|path| !path.is_empty())
            .map(str::to_owned)
            .collect(),
    )
}
