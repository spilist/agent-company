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
            confirmation: Some(confirmation::Confirmation::fixture(reproduced)),
        }
    }

    #[cfg(test)]
    pub(super) fn paired(previous_us: u64, current_us: u64) -> Self {
        let mut build = Self::fixture(false);
        build.confirmation = Some(confirmation::Confirmation::paired(previous_us, current_us));
        build
    }

    #[cfg(test)]
    pub(super) fn fixture_profile(slow_wiki: bool) -> Self {
        let phases = [
            Phase::Open,
            Phase::Journal,
            Phase::Conversations,
            Phase::Wiki,
            Phase::Board,
            Phase::History,
            Phase::Delivery,
            Phase::Finish,
        ];
        let mut wall_us = BTreeMap::new();
        let mut thread_cpu_us = BTreeMap::new();
        for phase in phases {
            let value = if slow_wiki && phase == Phase::Wiki {
                4_000
            } else {
                1_000
            };
            wall_us.insert(phase, value);
            thread_cpu_us.insert(phase, Some(value));
        }
        Self {
            started_unix_ms: None,
            run_queue_us: Some(32),
            threads: 1,
            comments: 1,
            proposals: 0,
            wall_us,
            thread_cpu_us,
            confirmation: Some(confirmation::Confirmation::fixture(slow_wiki)),
        }
    }

    pub(super) fn diagnosis_from(&self, baseline: Option<&Self>) -> Option<String> {
        baseline.map(|baseline| self.diagnosis(baseline))
    }

    pub(super) fn diagnosis(&self, baseline: &Self) -> String {
        let mut cpu = Vec::new();
        for phase in self.wall_us.keys() {
            if let (Some(current_cpu), Some(base_cpu)) = (
                self.thread_cpu_us.get(phase).copied().flatten(),
                baseline.thread_cpu_us.get(phase).copied().flatten(),
            ) && base_cpu >= 100
            {
                let ratio = current_cpu as f64 / base_cpu as f64;
                cpu.push((*phase, ratio));
            }
        }
        cpu.sort_by(|a, b| b.1.total_cmp(&a.1));
        let peak = cpu.first().copied();
        let median = cpu.get(cpu.len() / 2).map(|(_, ratio)| *ratio);
        let queue = match (self.run_queue_us, baseline.run_queue_us) {
            (Some(current), Some(base)) => format!(
                "run queue {:.1}ms vs {:.1}ms",
                base as f64 / 1000.0,
                current as f64 / 1000.0
            ),
            (Some(current), None) => {
                format!(
                    "run queue {:.1}ms (baseline unavailable)",
                    current as f64 / 1000.0
                )
            }
            _ => "run queue unavailable".into(),
        };
        let wall_total: u64 = self.wall_us.values().sum();
        let small_queue = self
            .run_queue_us
            .is_some_and(|queue| queue.saturating_mul(20) <= wall_total);
        let raised = cpu.iter().filter(|(_, ratio)| *ratio >= 1.25).count();
        let signal = match (peak, median) {
            (Some((phase, ratio)), Some(median))
                if ratio >= 1.5 && raised <= 2 && ratio >= median * 1.25 =>
            {
                format!("specific phase {phase:?} CPU {ratio:.2}x vs phase median {median:.2}x")
            }
            _ if raised >= 5 && small_queue => {
                "phase clocks rose broadly with a small run queue, contention-like".into()
            }
            _ if raised >= 5 => "phase clocks rose broadly; run queue was not small".into(),
            _ => "mixed phase clocks".into(),
        };
        format!("{signal}; {queue}")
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

pub(super) fn measure(root: &Path) -> Result<(f64, (f64, Build))> {
    median(|| snapshot(root))
}

fn median<T>(mut read: impl FnMut() -> Result<(f64, T)>) -> Result<(f64, (f64, T))> {
    let mut samples = [read()?, read()?, read()?, read()?, read()?];
    let first = samples[0].0;
    samples.sort_by(|a, b| a.0.total_cmp(&b.0));
    let [_, _, middle, _, _] = samples;
    Ok((middle.0, (first, middle.1)))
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
mod diagnosis_tests {
    use super::*;

    fn build(scale: impl Fn(Phase) -> u64, queue: u64) -> Build {
        let phases = [
            Phase::Open,
            Phase::Journal,
            Phase::Conversations,
            Phase::Wiki,
            Phase::Board,
            Phase::History,
            Phase::Delivery,
            Phase::Finish,
        ];
        let mut wall_us = BTreeMap::new();
        let mut thread_cpu_us = BTreeMap::new();
        for phase in phases {
            let value = scale(phase) * 1_000;
            wall_us.insert(phase, value);
            thread_cpu_us.insert(phase, Some(value));
        }
        Build {
            started_unix_ms: None,
            run_queue_us: Some(queue),
            threads: 1,
            comments: 1,
            proposals: 0,
            wall_us,
            thread_cpu_us,
            confirmation: None,
        }
    }

    #[test]
    fn broad_slow_cpu_with_small_queue_is_contention_like() {
        let baseline = build(|_| 1, 1_000);
        let current = build(|_| 2, 32);
        assert!(current.diagnosis(&baseline).contains("contention-like"));
    }

    #[test]
    fn one_slow_phase_is_named() {
        let baseline = build(|_| 1, 2_000);
        let current = build(
            |phase| {
                if phase == Phase::Wiki { 4 } else { 1 }
            },
            2_000,
        );
        let diagnosis = current.diagnosis(&baseline);
        assert!(diagnosis.contains("specific phase Wiki"), "{diagnosis}");
    }
}

#[cfg(test)]
mod tests;
