use super::{Result, generated};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

const WINDOW_MS: u64 = 300_000;
const WINDOW_TICKS: u64 = 100;
pub(super) const SAMPLE_MS: u64 = 60_000;
pub(super) const RECORD: &str = "progress.json";

mod members;
mod processes;
pub(crate) use members::apply;
pub(in crate::workspace::worker) use members::{
    CRON_MEMBER, CRON_RECORD, Member, cron_file, members, pane_claim, write_binding,
};
pub(super) use processes::Processes;
use processes::Usage;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Kind {
    Log,
    Cpu,
    Head,
    Turn,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub(super) struct Evidence {
    pub log: Option<u64>,
    pub head: Option<String>,
    pub turn: Option<u64>,
    pub cpu: BTreeMap<(i32, u64), Usage>,
    pub supported: bool,
    pub readable: bool,
    pub since: Option<u64>,
    pub newest: Option<u64>,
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
        cpu: processes.usage(claim.tree, claim.launcher, &claim.excluded),
        supported: processes.readable,
        readable,
        newest: processes.list.iter().map(|p| p.start).max(),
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
    #[serde(default)]
    baseline: bool,
    #[serde(default)]
    log: Option<u64>,
    #[serde(default)]
    head: Option<String>,
    #[serde(default)]
    turn: Option<u64>,
    #[serde(default)]
    newest: Option<u64>,
    #[serde(default)]
    cpu: Vec<(i32, u64, Usage)>,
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

    fn moved(&self, now: &Evidence, gained: u64, time: u64) -> Vec<Kind> {
        let mut kinds = Vec::new();
        if self.log.is_some() && now.log.is_some() && now.log != self.log {
            kinds.push(Kind::Log);
        }
        if self.head.is_some() && now.head.is_some() && now.head != self.head {
            kinds.push(Kind::Head);
        }
        if now
            .turn
            .is_some_and(|t| t > self.turn.unwrap_or(self.sampled_at))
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
        if gained > self.gained && gained.saturating_sub(reference) >= WINDOW_TICKS {
            kinds.push(Kind::Cpu);
        }
        kinds
    }

    pub(super) fn fold(&mut self, now: &Evidence, time: u64) -> bool {
        let first = self.sampled_at == 0;
        let before = self.cpu.iter().map(|&(p, s, u)| ((p, s), u)).collect();
        let since = self.newest.filter(|_| self.baseline);
        let (more, kept) = processes::gained(before, now, since);
        let gained = self.gained.saturating_add(more);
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
        if now.log.is_some() {
            self.log = now.log;
        }
        if now.head.is_some() {
            self.head.clone_from(&now.head);
        }
        self.turn = self.turn.max(now.turn);
        self.newest = now.newest;
        self.cpu = kept.into_iter().map(|((p, s), u)| (p, s, u)).collect();
        self.alive = now.cpu.values().any(|u| !u.agent && !u.ended);
        self.settled = first && now.readable && processes::used(&now.cpu) < WINDOW_TICKS;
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

#[cfg(test)]
#[path = "progress/failed_read_tests.rs"]
mod failed_read_tests;
