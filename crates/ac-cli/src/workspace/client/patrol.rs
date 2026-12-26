thread_local!(static PATROL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

pub(in crate::workspace) fn patrol() {
    PATROL.set(true);
}

pub(super) fn origin() -> &'static str {
    if PATROL.get() { "patrol" } else { "" }
}
