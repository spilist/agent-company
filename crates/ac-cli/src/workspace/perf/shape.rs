//! Tells a host-wide slowdown from one phase getting slower, using the private build timings.
use super::{Row, slow};
use crate::workspace::duty::generated::{contention_limit, sample_alarm};
use serde::Deserialize;
use std::collections::BTreeMap;

const MIN_PHASE_US: f64 = 1000.0;
const OUT_OF_LINE: f64 = 1.5;
const SHARE_OF_BASELINE: f64 = 0.25;

#[derive(Deserialize)]
struct Timing {
    #[serde(default)]
    thread_cpu_us: BTreeMap<String, Option<u64>>,
    #[serde(default)]
    run_queue_us: Option<u64>,
    #[serde(default)]
    load1_milli: Option<u64>,
    #[serde(default)]
    cpus: Option<u64>,
}

fn timing(row: &Row) -> Option<Timing> {
    serde_json::from_str(row.build.as_ref()?.get()).ok()
}

/// CPU growth per phase that both rows measured, with the median growth as the host factor.
type Growth = (Vec<(String, f64, f64)>, f64);

fn growth(previous: &Row, current: &Row) -> Option<Growth> {
    let (before, now) = (timing(previous)?, timing(current)?);
    let mut phases: Vec<(String, f64, f64)> = before
        .thread_cpu_us
        .iter()
        .filter_map(|(name, base)| {
            let (base, cur) = (base.as_ref()?, now.thread_cpu_us.get(name)?.as_ref()?);
            (*base as f64 >= MIN_PHASE_US).then(|| (name.clone(), *base as f64, *cur as f64))
        })
        .collect();
    if phases.len() < 3 {
        return None;
    }
    let mut ratios: Vec<f64> = phases.iter().map(|(_, b, c)| c / b).collect();
    ratios.sort_by(f64::total_cmp);
    let host = ratios[ratios.len() / 2];
    phases.sort_by(|a, b| (b.2 / b.1).total_cmp(&(a.2 / a.1)));
    Some((phases, host))
}

/// True only when every phase grew alike; unknown timings never claim contention.
pub(super) fn contention(previous: Option<&Row>, current: &Row) -> bool {
    let Some((phases, host)) = previous.and_then(|p| growth(p, current)) else {
        return false;
    };
    let total: f64 = phases.iter().map(|(_, b, _)| b).sum();
    host > 1.0
        && !phases.iter().any(|(_, base, cur)| {
            *cur > OUT_OF_LINE * host * base && cur - host * base >= SHARE_OF_BASELINE * total
        })
}

/// One line for the incident: per-phase growth and the load around the sample.
pub(super) fn clue(previous: Option<&Row>, current: &Row) -> Option<String> {
    let (phases, host) = growth(previous?, current)?;
    let list: Vec<String> = phases
        .iter()
        .take(3)
        .map(|(name, base, cur)| format!("{name} {:.2}x", cur / base))
        .collect();
    let now = timing(current)?;
    let load = match (now.load1_milli, now.cpus) {
        (Some(load), Some(cpus)) => format!(", load {:.1}/{cpus} cores", load as f64 / 1000.0),
        _ => String::new(),
    };
    let queue = now.run_queue_us.map_or(String::new(), |us| {
        format!(", run queue {:.1} ms", us as f64 / 1000.0)
    });
    Some(format!(
        "Thread CPU vs baseline, largest first: {} (host median {host:.2}x{queue}{load}).",
        list.join(", ")
    ))
}

/// Whether a slow sample may open work, and the run of slow installs it extends.
pub(super) fn judge(
    previous: Option<&Row>,
    current: &Row,
    ratio: Option<f64>,
    streak: u64,
    measured: bool,
    active: bool,
) -> (bool, u64) {
    let alarm = sample_alarm(
        slow(ratio),
        streak > 0 || contention(previous, current),
        streak,
    );
    let next = match (measured && !active && !alarm, slow(ratio)) {
        (false, _) if active || alarm => 0,
        (false, _) => streak,
        (true, true) => (streak + 1).min(contention_limit()),
        (true, false) => 0,
    };
    (alarm, next)
}
