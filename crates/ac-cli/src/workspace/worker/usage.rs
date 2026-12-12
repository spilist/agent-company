//! The enabled seat timer keeps Overlord's demand-gated collector awake even without work.
use super::{overlord, rotation_generated::refresh_due};
use std::{sync::Mutex, time::Instant};

pub(super) fn periodic() {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let Ok(mut last) = LAST.try_lock() else {
        return;
    };
    if last.is_some_and(|at| !refresh_due(at.elapsed().as_secs())) {
        return;
    }
    *last = Some(Instant::now());
    let Ok(base) = super::reclaim::base() else {
        return;
    };
    let _ = overlord::quotas(&base);
}
