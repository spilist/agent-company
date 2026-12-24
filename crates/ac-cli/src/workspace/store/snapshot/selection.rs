#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::workspace) enum SnapshotKind {
    Full,
    First,
    Look,
}

#[derive(Clone, Copy)]
pub(in crate::workspace) struct Screen<'a> {
    pub selected: Option<&'a str>,
    pub after: Option<i64>,
    pub amended_after: Option<u64>,
    pub scope: Option<&'a str>,
    pub opening: bool,
}

pub(in crate::workspace) struct Selection<'a> {
    pub session: Option<&'a str>,
    pub viewer: Option<&'a str>,
    pub task: Option<&'a str>,
    pub kind: SnapshotKind,
    pub screen: Option<Screen<'a>>,
    pub detail: bool,
}
