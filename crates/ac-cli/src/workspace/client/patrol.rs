thread_local!(static PATROL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

/// Marks every command this thread sends from now on.
pub(in crate::workspace) fn patrol() {
    PATROL.set(true);
}

pub(super) fn origin() -> &'static str {
    if PATROL.get() { "patrol" } else { "" }
}
