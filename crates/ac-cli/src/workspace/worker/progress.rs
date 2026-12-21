use super::{Result, generated};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

const WINDOW_MS: u64 = 300_000;
const WINDOW_TICKS: u64 = 100;
pub(super) const SAMPLE_MS: u64 = 60_000;
pub(super) const RECORD: &str = "progress.json";

mod members;
pub(crate) use members::bind_turn;
pub(in crate::workspace::worker) use members::{
    CRON_MEMBER, CRON_RECORD, Member, cron_file, members, pane_claim, write_binding,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Kind {
    Log,
    Cpu,
    Head,
    Turn,
}

#[derive(Debug, Clone)]
pub(super) struct Process {
    pub pid: i32,
    pub parent: i32,
    pub start: u64,
    pub ticks: u64,
    pub cwd: Option<PathBuf>,
}

pub(super) struct Processes {
    pub list: Vec<Process>,
    pub readable: bool,
    pub complete: bool,
}

impl Processes {
    pub(super) fn read() -> Self {
        let Ok(entries) = fs::read_dir("/proc") else {
            return Self {
                list: Vec::new(),
                readable: false,
                complete: false,
            };
        };
        let uid = rustix::process::geteuid().as_raw();
        let mut list = Vec::new();
        let mut complete = true;
        for entry in entries {
            use std::os::unix::fs::MetadataExt;
            let Ok(entry) = entry else {
                complete = false;
                continue;
            };
            let Ok(pid) = entry.file_name().to_string_lossy().parse::<i32>() else {
                continue;
            };
            match entry.metadata() {
                Ok(m) if m.uid() == uid => (),
                Ok(_) => continue,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => {
                    complete = false;
                    continue;
                }
            }
            let stat = match fs::read(entry.path().join("stat")) {
                Ok(bytes) => bytes,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) if e.raw_os_error() == Some(rustix::io::Errno::SRCH.raw_os_error()) => {
                    continue;
                }
                Err(_) => {
                    complete = false;
                    continue;
                }
            };
            let Some(mut process) = parse_stat(pid, &String::from_utf8_lossy(&stat)) else {
                continue;
            };
            process.cwd = match fs::read_link(entry.path().join("cwd")) {
                Ok(cwd) => Some(cwd),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => None,
            };
            list.push(process);
        }
        Self {
            list,
            readable: true,
            complete,
        }
    }

    pub(super) fn complete_for(
        &self,
        tree: &Path,
        launcher: Option<i32>,
        excluded: &[i32],
    ) -> bool {
        let Some(since) = self
            .list
            .iter()
            .find(|p| Some(p.pid) == launcher)
            .map(|p| p.start)
        else {
            return self.complete;
        };
        let counted = self.members(tree, launcher, excluded);
        self.complete
            && !self.list.iter().any(|p| {
                p.cwd.is_none() && p.start >= since && !counted.contains_key(&(p.pid, p.start))
            })
    }

    pub(super) fn members(
        &self,
        tree: &Path,
        launcher: Option<i32>,
        excluded: &[i32],
    ) -> BTreeMap<(i32, u64), u64> {
        let parent: BTreeMap<i32, i32> = self.list.iter().map(|p| (p.pid, p.parent)).collect();
        let agent: BTreeSet<i32> = self
            .list
            .iter()
            .filter(|p| launcher == Some(p.pid) || launcher == Some(p.parent))
            .map(|p| p.pid)
            .chain(excluded.iter().copied())
            .collect();
        let below = |mut pid: i32| {
            let mut steps = 0;
            while let Some(&up) = parent.get(&pid) {
                if launcher == Some(up) {
                    return true;
                }
                if up <= 1 || steps > 64 {
                    return false;
                }
                pid = up;
                steps += 1;
            }
            false
        };
        self.list
            .iter()
            .filter(|p| !agent.contains(&p.pid))
            .filter(|p| p.cwd.as_ref().is_some_and(|c| c.starts_with(tree)) || below(p.pid))
            .map(|p| ((p.pid, p.start), p.ticks))
            .collect()
    }
}

fn parse_stat(pid: i32, stat: &str) -> Option<Process> {
    let fields: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
    let state = *fields.first()?;
    if state == "Z" || state == "X" {
        return None;
    }
    let number = |index: usize| fields.get(index)?.parse::<u64>().ok();
    Some(Process {
        pid,
        parent: fields.get(1)?.parse().ok()?,
        ticks: number(11)?.checked_add(number(12)?)?,
        start: number(19)?,
        cwd: None,
    })
}

#[derive(Debug, Default, Clone, PartialEq)]
pub(super) struct Evidence {
    pub log: Option<u64>,
    pub head: Option<String>,
    pub turn: Option<u64>,
    pub cpu: BTreeMap<(i32, u64), u64>,
    pub supported: bool,
    pub readable: bool,
    pub since: Option<u64>,
}

fn millis(time: std::time::SystemTime) -> Option<u64> {
    let since = time.duration_since(std::time::UNIX_EPOCH).ok()?;
    u64::try_from(since.as_millis()).ok()
}

pub(super) fn evidence(processes: &Processes, claim: &Claim) -> Evidence {
    let meta = claim
        .log
        .as_deref()
        .and_then(|path| fs::metadata(path).ok());
    let modified = meta
        .as_ref()
        .and_then(|m| m.modified().ok())
        .and_then(millis);
    let head = crate::slots::line(claim.tree, &["rev-parse", "HEAD"]).ok();
    let readable = processes.complete_for(claim.tree, claim.launcher, &claim.excluded)
        && head.is_some()
        && (claim.log.is_none() || meta.is_some());
    Evidence {
        log: meta.map(|m| m.len()),
        head,
        turn: claim.turn,
        cpu: processes.members(claim.tree, claim.launcher, &claim.excluded),
        supported: processes.readable,
        readable,
        since: [modified, claim.started, claim.turn]
            .into_iter()
            .flatten()
            .max(),
    }
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct State {
    pub claim: String,
    pub sampled_at: u64,
    pub advanced_at: u64,
    #[serde(default)]
    pub kinds: Vec<Kind>,
    #[serde(default)]
    pub readable: bool,
    #[serde(default)]
    pub supported: bool,
    #[serde(default)]
    pub candidate: bool,
    #[serde(default)]
    pub alive: bool,
    #[serde(default)]
    settled: bool,
    /// The last sample read everything, so what it did not show was absent, not unseen.
    #[serde(default)]
    baseline: bool,
    #[serde(default)]
    log: Option<u64>,
    #[serde(default)]
    head: Option<String>,
    #[serde(default)]
    turn: Option<u64>,
    #[serde(default)]
    cpu: Vec<(i32, u64, u64)>,
    #[serde(default)]
    pub sortie: Option<String>,
    #[serde(default)]
    gained: u64,
    #[serde(default)]
    history: Vec<(u64, u64)>,
}

impl State {
    pub(super) fn begin(claim: &str) -> Self {
        Self {
            claim: claim.to_owned(),
            ..Self::default()
        }
    }

    fn gained(&self, now: &Evidence) -> u64 {
        let before: BTreeMap<(i32, u64), u64> = self
            .cpu
            .iter()
            .map(|&(pid, start, ticks)| ((pid, start), ticks))
            .collect();
        now.cpu
            .iter()
            .map(|(id, &ticks)| match before.get(id) {
                Some(&was) => ticks.saturating_sub(was),
                // A process the last sample could not have listed was not in its baseline:
                // its accumulated ticks are not work done since.
                None if self.baseline => ticks,
                None => 0,
            })
            .sum()
    }

    fn moved(&self, now: &Evidence, gained: u64, time: u64) -> Vec<Kind> {
        let mut kinds = Vec::new();
        // A reading that failed is no evidence, and a baseline that never read is none to
        // compare with: only two successful readings that differ are movement.
        if self.log.is_some() && now.log.is_some() && now.log != self.log {
            kinds.push(Kind::Log);
        }
        if self.head.is_some() && now.head.is_some() && now.head != self.head {
            kinds.push(Kind::Head);
        }
        if now.turn.is_some()
            && now.turn != self.turn
            // With no earlier turn, only one that began after the last sample is new; an old
            // one merely became visible.
            && (self.turn.is_some() || now.turn.is_some_and(|t| t > self.sampled_at))
        {
            kinds.push(Kind::Turn);
        }
        let reference = self
            .history
            .iter()
            .rev()
            .find(|(at, _)| at.saturating_add(WINDOW_MS) <= time)
            .or(self.history.first())
            .map_or(gained, |&(_, total)| total);
        if gained.saturating_sub(reference) >= WINDOW_TICKS {
            kinds.push(Kind::Cpu);
        }
        kinds
    }

    pub(super) fn fold(&mut self, now: &Evidence, time: u64) -> bool {
        let first = self.sampled_at == 0;
        let gained = if first {
            0
        } else {
            self.gained.saturating_add(self.gained(now))
        };
        let kinds = if first {
            self.advanced_at = now.since.unwrap_or(0).min(time);
            Vec::new()
        } else {
            self.moved(now, gained, time)
        };
        let was = self.class(time) == generated::Progress::Candidate;
        let Some(advanced) =
            generated::sampled(self.sampled_at, self.advanced_at, time, !kinds.is_empty())
        else {
            return false;
        };
        self.candidate |= was;
        if !kinds.is_empty() {
            self.kinds = kinds;
        }
        self.advanced_at = advanced;
        self.sampled_at = time;
        self.readable = now.readable && !first;
        self.supported = now.supported;
        self.baseline = now.readable;
        // The last successful reading survives a failed one, so A, unreadable, A is no change.
        if now.log.is_some() {
            self.log = now.log;
        }
        if now.head.is_some() {
            self.head.clone_from(&now.head);
        }
        if now.turn.is_some() {
            self.turn = now.turn;
        }
        let mut cpu: BTreeMap<(i32, u64), u64> = if now.readable {
            BTreeMap::new()
        } else {
            // An incomplete listing may miss a live process; forgetting its ticks would
            // count them all as new work when it reappears.
            self.cpu.iter().map(|&(p, s, t)| ((p, s), t)).collect()
        };
        cpu.extend(now.cpu.iter().map(|(&id, &t)| (id, t)));
        self.cpu = cpu.into_iter().map(|((p, s), t)| (p, s, t)).collect();
        self.alive = !now.cpu.is_empty();
        self.settled = first && now.readable && now.cpu.values().sum::<u64>() < WINDOW_TICKS;
        self.gained = gained;
        self.history.push((time, gained));
        let keep = self
            .history
            .iter()
            .rposition(|(at, _)| at.saturating_add(WINDOW_MS) <= time)
            .unwrap_or(0);
        self.history.drain(..keep);
        true
    }

    pub(super) fn class(&self, at: u64) -> generated::Progress {
        let prev = if self.candidate {
            generated::Progress::Candidate
        } else {
            generated::Progress::Running
        };
        let ordered = self.advanced_at <= self.sampled_at && self.sampled_at <= at;
        generated::progress(self.readable && ordered, self.advanced_at, at, prev)
    }

    pub(super) fn quiet(&self, now: u64) -> bool {
        let baseline = State {
            readable: self.settled,
            ..self.clone()
        };
        !self.supported
            || self.class(now) == generated::Progress::Candidate
            || baseline.class(now) == generated::Progress::Candidate
    }

    pub(super) fn moved_recently(&self, now: u64) -> bool {
        matches!(
            self.class(now),
            generated::Progress::Running | generated::Progress::Recovered
        )
    }

    pub(super) fn stop(&self, now: u64, bound: u64) -> bool {
        self.readable
            && self.advanced_at <= now
            && generated::turn_stop(self.advanced_at, now, bound, self.alive)
    }
}

pub(super) struct Claim<'a> {
    pub token: &'a str,
    pub tree: &'a Path,
    pub record: PathBuf,
    pub launcher: Option<i32>,
    pub excluded: Vec<i32>,
    pub log: Option<PathBuf>,
    pub turn: Option<u64>,
    pub started: Option<u64>,
    pub sortie: Option<String>,
}

pub(super) fn observe(claim: &Claim, processes: Option<&Processes>, now: u64) -> Result<State> {
    sample(claim, processes, now, false)
}

pub(super) fn observe_now(claim: &Claim, now: u64) -> Result<State> {
    sample(claim, None, now, true)
}

pub(super) fn confirm_stop(
    cached: Option<State>,
    fresh: impl FnOnce() -> Option<State>,
    now: u64,
    bound: u64,
) -> bool {
    cached.is_some_and(|s| s.stop(now, bound)) && fresh().is_some_and(|s| s.stop(now, bound))
}

pub(super) fn fits(state: &State, sortie: &Option<String>) -> bool {
    sortie.is_none() || state.sortie == *sortie
}

fn due(state: &State, now: u64) -> bool {
    now >= state.sampled_at.saturating_add(SAMPLE_MS)
}

fn sample(claim: &Claim, processes: Option<&Processes>, now: u64, fresh: bool) -> Result<State> {
    if let Some(state) = load(&claim.record, claim.token)
        .filter(|s| !fresh && fits(s, &claim.sortie) && !due(s, now))
    {
        return Ok(state);
    }
    let owned;
    let processes = match processes {
        Some(p) => p,
        None => {
            owned = Processes::read();
            &owned
        }
    };
    let taken = evidence(processes, claim);
    crate::slots::with_claim(claim.token, |_| -> Result<State> {
        let mut state = load(&claim.record, claim.token)
            .filter(|s| fits(s, &claim.sortie))
            .unwrap_or_else(|| State::begin(claim.token));
        if claim.sortie.is_some() {
            state.sortie.clone_from(&claim.sortie);
        }
        if (fresh || due(&state, now)) && state.fold(&taken, now) {
            save(&claim.record, &state)?;
        }
        Ok(state)
    })?
}

fn load(path: &Path, claim: &str) -> Option<State> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice::<State>(&bytes)
        .ok()
        .filter(|s| s.claim == claim)
}

fn save(path: &Path, state: &State) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let staged = path.with_extension("json.new");
    fs::write(&staged, serde_json::to_vec(state)?)?;
    fs::rename(staged, path)?;
    Ok(())
}

#[cfg(test)]
#[path = "progress_tests.rs"]
mod tests;
