//! Private diagnostics for the single full snapshot timed by the installer.
use super::{super::store, Result};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    path::Path,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::workspace) enum Phase {
    Open,
    Journal,
    Conversations,
    Wiki,
    Board,
    History,
    Delivery,
    Finish,
}

#[derive(Serialize)]
pub(super) struct Build {
    started_unix_ms: Option<u64>,
    run_queue_us: Option<u64>,
    load1_milli: Option<u64>,
    cpus: Option<usize>,
    threads: usize,
    comments: usize,
    proposals: usize,
    wall_us: BTreeMap<Phase, u64>,
    thread_cpu_us: BTreeMap<Phase, Option<u64>>,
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

fn load1_milli() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/loadavg").ok()?;
    let load: f64 = text.split_whitespace().next()?.parse().ok()?;
    Some((load * 1000.0) as u64)
}

pub(super) fn measure(root: &Path) -> Result<(f64, Build)> {
    let mut best = measure_once(root)?;
    let runs = std::env::var("AC_PERF_RUNS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(RUNS);
    for _ in 1..runs {
        match measure_once(root) {
            Ok(next) if next.0 < best.0 => best = next,
            Ok(_) => (),
            Err(_) => break,
        }
    }
    Ok(best)
}

const RUNS: usize = 3;

fn measure_once(root: &Path) -> Result<(f64, Build)> {
    let load = load1_milli();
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
    let view = store::snapshot(root, None, None, None, false, &mut measured)?;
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
            load1_milli: load,
            cpus: std::thread::available_parallelism().ok().map(|n| n.get()),
            threads: view.threads.len(),
            comments: view.comments.len(),
            proposals: view.wiki.proposals.len(),
            wall_us,
            thread_cpu_us,
        },
    ))
}
