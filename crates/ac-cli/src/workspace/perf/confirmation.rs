use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Pair {
    previous_us: u64,
    current_us: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Confirmation {
    pairs: Vec<Pair>,
    median_ratio: Option<f64>,
    pub reproduced: bool,
    load_1: Option<f64>,
    cpus: Option<usize>,
}

#[cfg(test)]
impl Confirmation {
    pub(super) fn fixture(reproduced: bool) -> Self {
        Self {
            pairs: Vec::new(),
            median_ratio: Some(if reproduced { 2.0 } else { 1.0 }),
            reproduced,
            load_1: None,
            cpus: None,
        }
    }
}

impl Confirmation {
    pub(super) fn observation(&self) -> Option<bool> {
        self.median_ratio
            .filter(|ratio| ratio.is_finite() && *ratio > 0.0)
            .map(|_| self.reproduced)
    }

    pub(super) fn summary(&self) -> String {
        let median = self
            .median_ratio
            .map(|ratio| format!("{ratio:.2}x"))
            .unwrap_or_else(|| "unavailable".into());
        let load = self
            .load_1
            .zip(self.cpus)
            .map(|(load, cpus)| format!("; host load {load:.2}/{cpus} CPUs"))
            .unwrap_or_default();
        format!(
            "same-host previous/current median {median} over {} pairs{load}",
            self.pairs.len()
        )
    }
}

const ROUNDS: usize = 3;
const TIMEOUT: Duration = Duration::from_secs(10);

fn timed(executable: &Path, store: &Path, current: bool) -> Option<u64> {
    let started = Instant::now();
    let mut child = Command::new(executable)
        .args(["workspace", "admin-show"])
        .arg(store)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => {
                #[cfg(debug_assertions)]
                if let Some(millis) = std::env::var(if current {
                    "AC_PERF_CONFIRM_CURRENT_DELAY_MS"
                } else {
                    "AC_PERF_CONFIRM_PREVIOUS_DELAY_MS"
                })
                .ok()
                .and_then(|value| value.parse::<u64>().ok())
                {
                    std::thread::sleep(Duration::from_millis(millis));
                }
                return started.elapsed().as_micros().try_into().ok();
            }
            Ok(Some(_)) => return None,
            Ok(None) if started.elapsed() < TIMEOUT => {
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

fn load_one() -> Option<f64> {
    fs::read_to_string("/proc/loadavg")
        .ok()?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

fn ratio(pair: &Pair) -> Option<f64> {
    (pair.previous_us >= 1_000).then(|| pair.current_us as f64 / pair.previous_us as f64)
}

fn classification(pairs: &[Pair]) -> (Option<f64>, bool) {
    let mut ratios: Vec<f64> = pairs.iter().filter_map(ratio).collect();
    ratios.sort_by(f64::total_cmp);
    let median = (ratios.len() == ROUNDS).then(|| ratios[ROUNDS / 2]);
    let fast = ratios
        .iter()
        .filter(|ratio| **ratio > super::REGRESSION)
        .count();
    (
        median,
        median.is_some_and(|ratio| ratio > super::REGRESSION) && fast >= 2,
    )
}

pub(super) fn measure(
    store: &Path,
    previous: Option<&Path>,
    current: &Path,
) -> Option<Confirmation> {
    let previous = previous?;
    if !previous.is_file() || !current.is_file() {
        return None;
    }
    let load_1 = load_one();
    let mut pairs = Vec::with_capacity(ROUNDS);
    for round in 0..ROUNDS {
        let (previous_us, current_us) = if round % 2 == 0 {
            (timed(previous, store, false)?, timed(current, store, true)?)
        } else {
            let current_us = timed(current, store, true)?;
            (timed(previous, store, false)?, current_us)
        };
        pairs.push(Pair {
            previous_us,
            current_us,
        });
    }
    let (median_ratio, reproduced) = classification(&pairs);
    Some(Confirmation {
        pairs,
        median_ratio,
        reproduced,
        load_1,
        cpus: std::thread::available_parallelism()
            .ok()
            .map(|count| count.get()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(previous: &[u64], current: &[u64]) -> Vec<Pair> {
        previous
            .iter()
            .zip(current)
            .map(|(&previous_us, &current_us)| Pair {
                previous_us,
                current_us,
            })
            .collect()
    }

    #[test]
    fn only_current_slow_reproduces() {
        let (median, reproduced) = classification(&pairs(
            &[100_000, 100_000, 100_000],
            &[170_000, 165_000, 180_000],
        ));
        assert!(reproduced, "{median:?}");
        assert!(median.unwrap() > 1.5);
    }

    #[test]
    fn shared_slowdown_and_one_outlier_do_not_reproduce() {
        assert!(
            !classification(&pairs(
                &[160_000, 160_000, 160_000],
                &[165_000, 160_000, 170_000],
            ))
            .1
        );
        assert!(
            !classification(&pairs(
                &[100_000, 100_000, 100_000],
                &[180_000, 105_000, 110_000],
            ))
            .1
        );
    }
}
