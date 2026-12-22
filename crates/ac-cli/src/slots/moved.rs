use std::{
    sync::{Condvar, Mutex},
    time::Duration,
};

static MOVED: (Mutex<u64>, Condvar) = (Mutex::new(0), Condvar::new());

pub(crate) fn moved() {
    *MOVED.0.lock().unwrap_or_else(|e| e.into_inner()) += 1;
    MOVED.1.notify_all();
}

pub(crate) fn wait_moved(longest: Duration) {
    let count = MOVED.0.lock().unwrap_or_else(|e| e.into_inner());
    let seen = *count;
    let _ = MOVED
        .1
        .wait_timeout_while(count, longest, |count| *count == seen);
}
