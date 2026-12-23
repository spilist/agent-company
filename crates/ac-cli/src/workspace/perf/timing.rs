use super::{super::store, Result, confirmation};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::Path,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::workspace) enum Phase {
    Open,
    Inputs,
    Journal,
    Conversations,
    Wiki,
    Board,
    History,
    Delivery,
    Finish,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Build {
    started_unix_ms: Option<u64>,
    run_queue_us: Option<u64>,
    threads: usize,
    comments: usize,
    proposals: usize,
    wall_us: BTreeMap<Phase, u64>,
    thread_cpu_us: BTreeMap<Phase, Option<u64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmation: Option<confirmation::Confirmation>,
}

impl Build {
    #[cfg(test)]
    pub(super) fn fixture(reproduced: bool) -> Self {
        Self {
            started_unix_ms: None,
            run_queue_us: None,
            threads: 0,
            comments: 0,
            proposals: 0,
            wall_us: BTreeMap::new(),
            thread_cpu_us: BTreeMap::new(),
            confirmation: Some(confirmation::Confirmation::paired(
                100_000,
                if reproduced { 200_000 } else { 100_000 },
            )),
        }
    }
}

fn thread_cpu() -> Option<Duration> {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        use rustix::time::{ClockId, DynamicClockId, clock_gettime_dynamic};
        clock_gettime_dynamic(DynamicClockId::Known(ClockId::ThreadCPUTime))
            .ok()?
            .try_into()
            .ok()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    None
}

// Linux reports nanoseconds runnable but waiting for a CPU in the second field.
fn run_queue_ns() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/thread-self/schedstat")
            .ok()?
            .split_whitespace()
            .nth(1)?
            .parse()
            .ok()
    }
    #[cfg(not(target_os = "linux"))]
    None
}

pub(super) fn measure(root: &Path) -> Result<(f64, Build)> {
    median(|| snapshot(root))
}

fn median<T>(mut read: impl FnMut() -> Result<(f64, T)>) -> Result<(f64, T)> {
    let mut samples = [read()?, read()?, read()?, read()?, read()?];
    samples.sort_by(|a, b| a.0.total_cmp(&b.0));
    let [_, _, middle, _, _] = samples;
    Ok(middle)
}

fn snapshot(root: &Path) -> Result<(f64, Build)> {
    let mut wall_us = BTreeMap::new();
    let mut thread_cpu_us = BTreeMap::new();
    let queued = run_queue_ns();
    let started_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|t| t.as_millis().try_into().ok());
    let mut cpu = thread_cpu();
    let start = Instant::now();
    let mut previous = start;
    let mut measured = |phase| {
        let end = Instant::now();
        let now = thread_cpu();
        let used = now.zip(cpu).and_then(|(a, b)| a.checked_sub(b));
        wall_us.insert(phase, (end - previous).as_micros() as u64);
        thread_cpu_us.insert(phase, used.map(|t| t.as_micros() as u64));
        previous = end;
        cpu = now;
    };
    let view = store::snapshot(
        root,
        store::Selection {
            session: None,
            viewer: None,
            task: None,
            kind: store::SnapshotKind::Full,
            screen: None,
            detail: true,
        },
        &mut measured,
    )?;
    measured(Phase::Finish);
    let ms = (previous - start).as_secs_f64() * 1000.0;
    let run_queue_us = queued
        .and_then(|before| run_queue_ns()?.checked_sub(before))
        .map(|ns| ns / 1000);
    Ok((
        ms,
        Build {
            started_unix_ms,
            run_queue_us,
            threads: view.threads.len(),
            comments: view.comments.len(),
            proposals: view.wiki.proposals.len(),
            wall_us,
            thread_cpu_us,
            confirmation: None,
        },
    ))
}

#[cfg(test)]
mod tests;
