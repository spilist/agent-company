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
    #[serde(alias = "median_ratio")]
    fastest_ratio: Option<f64>,
    pub reproduced: bool,
    load_1: Option<f64>,
    cpus: Option<usize>,
}

#[cfg(test)]
impl Confirmation {
    pub(super) fn fixture(reproduced: bool) -> Self {
        Self {
            pairs: Vec::new(),
            fastest_ratio: Some(if reproduced { 2.0 } else { 1.0 }),
            reproduced,
            load_1: None,
            cpus: None,
        }
    }
}

#[cfg(test)]
impl Confirmation {
    pub(super) fn paired(previous_us: u64, current_us: u64) -> Self {
        let pairs = vec![
            Pair {
                previous_us,
                current_us,
            };
            ROUNDS
        ];
        let (fastest_ratio, reproduced) = classification(&pairs);
        Self {
            pairs,
            fastest_ratio,
            reproduced,
            load_1: None,
            cpus: None,
        }
    }
}

impl Confirmation {
    pub(super) fn observation(&self) -> Option<bool> {
        self.fastest_ratio
            .filter(|ratio| ratio.is_finite() && *ratio > 0.0)
            .map(|_| self.reproduced)
    }

    pub(super) fn improved(&self) -> bool {
        let swapped: Vec<Pair> = self
            .pairs
            .iter()
            .map(|pair| Pair {
                previous_us: pair.current_us,
                current_us: pair.previous_us,
            })
            .collect();
        classification(&swapped).1
    }

    pub(super) fn summary(&self) -> String {
        let ratio = self
            .fastest_ratio
            .map(|ratio| format!("{ratio:.2}x"))
            .unwrap_or_else(|| "unavailable".into());
        let slow = self
            .pairs
            .iter()
            .filter(|pair| pair.previous_us >= 1_000)
            .filter(|pair| pair.current_us as f64 / pair.previous_us as f64 > super::REGRESSION)
            .count();
        let load = self
            .load_1
            .zip(self.cpus)
            .map(|(load, cpus)| format!("; host load {load:.2}/{cpus} CPUs"))
            .unwrap_or_default();
        format!(
            "same-host fastest current/previous {ratio}, {slow}/{} pairs above 1.5x{load}",
            self.pairs.len()
        )
    }
}

const ROUNDS: usize = 3;
const TIMEOUT: Duration = Duration::from_secs(10);

fn timed(executable: &Path, store: &Path, current: bool) -> Option<u64> {
    timed_within(executable, store, current, TIMEOUT)
}

fn timed_within(executable: &Path, store: &Path, current: bool, limit: Duration) -> Option<u64> {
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
            Ok(None) if started.elapsed() < limit => {
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return current.then(|| limit.as_micros().try_into().ok()).flatten();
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

fn classification(pairs: &[Pair]) -> (Option<f64>, bool) {
    if pairs.len() != ROUNDS || pairs.iter().any(|pair| pair.previous_us < 1_000) {
        return (None, false);
    }
    let fastest_previous = pairs.iter().map(|p| p.previous_us).min();
    let fastest_current = pairs.iter().map(|p| p.current_us).min();
    let ratio = fastest_previous
        .zip(fastest_current)
        .map(|(previous, current)| current as f64 / previous as f64);
    let paired: Vec<f64> = pairs
        .iter()
        .map(|pair| pair.current_us as f64 / pair.previous_us as f64)
        .collect();
    let reproduced = ratio.is_some()
        && paired.iter().all(|ratio| *ratio > 1.0)
        && paired
            .iter()
            .filter(|ratio| **ratio > super::REGRESSION)
            .count()
            >= ROUNDS - 1;
    (ratio, reproduced)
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
    let (fastest_ratio, reproduced) = classification(&pairs);
    Some(Confirmation {
        pairs,
        fastest_ratio,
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
    fn a_current_release_that_times_out_counts_as_slow() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let hang = dir.path().join("hang");
        fs::write(&hang, "#!/bin/sh\nexec sleep 5\n").unwrap();
        fs::set_permissions(&hang, fs::Permissions::from_mode(0o700)).unwrap();
        let limit = Duration::from_millis(100);
        assert_eq!(timed_within(&hang, dir.path(), true, limit), Some(100_000));
        assert_eq!(timed_within(&hang, dir.path(), false, limit), None);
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

    #[test]
    fn mixed_pairs_with_one_fast_previous_run_do_not_reproduce() {
        assert!(
            !classification(&pairs(
                &[100_000, 200_000, 200_000],
                &[160_000, 160_000, 160_000],
            ))
            .1
        );
        assert!(
            !classification(&pairs(
                &[100_000, 200_000, 200_000],
                &[160_000, 160_000, 310_000],
            ))
            .1
        );
        assert!(
            !classification(&pairs(
                &[100_000, 160_000, 100_000],
                &[160_000, 160_000, 160_000],
            ))
            .1
        );
    }

    #[test]
    fn majority_slowdown_with_one_fast_current_run_reproduces() {
        let (ratio, reproduced) = classification(&pairs(
            &[100_000, 200_000, 200_000],
            &[140_000, 400_000, 400_000],
        ));
        assert!(reproduced, "{ratio:?}");
    }

    #[test]
    fn contention_noise_from_the_same_binary_does_not_reproduce() {
        let (ratio, reproduced) = classification(&pairs(
            &[429_793, 423_158, 290_383],
            &[356_103, 673_422, 870_026],
        ));
        assert!(!reproduced, "{ratio:?}");
        let (ratio, reproduced) = classification(&pairs(
            &[429_793, 423_158, 290_383],
            &[1_206_103, 1_523_422, 1_720_026],
        ));
        assert!(reproduced, "{ratio:?}");
        assert!(
            classification(&pairs(&[999, 999, 999], &[5_000, 5_000, 5_000]))
                .0
                .is_none()
        );
        assert!(
            classification(&pairs(&[100_000, 100_000], &[200_000, 200_000]))
                .0
                .is_none()
        );
    }
}
