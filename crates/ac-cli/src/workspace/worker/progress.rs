use super::{Result, generated};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

const WORK_TICKS_PER_MINUTE: u64 = 20;
pub(super) const SAMPLE_MS: u64 = 60_000;
pub(super) const RECORD: &str = "progress.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Kind {
    Log,
    Cpu,
    Head,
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
}

impl Processes {
    pub(super) fn read() -> Self {
        let Ok(entries) = fs::read_dir("/proc") else {
            return Self {
                list: Vec::new(),
                readable: false,
            };
        };
        let uid = rustix::process::geteuid().as_raw();
        let mut list = Vec::new();
        for entry in entries.flatten() {
            use std::os::unix::fs::MetadataExt;
            let Ok(pid) = entry.file_name().to_string_lossy().parse::<i32>() else {
                continue;
            };
            if entry.metadata().map_or(true, |m| m.uid() != uid) {
                continue;
            }
            let Some(mut process) = fs::read_to_string(entry.path().join("stat"))
                .ok()
                .and_then(|stat| parse_stat(pid, &stat))
            else {
                continue;
            };
            process.cwd = fs::read_link(entry.path().join("cwd")).ok();
            list.push(process);
        }
        Self {
            list,
            readable: true,
        }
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
    pub cpu: BTreeMap<(i32, u64), u64>,
    pub readable: bool,
    pub since: Option<u64>,
}

pub(super) fn evidence(
    processes: &Processes,
    tree: &Path,
    launcher: Option<i32>,
    excluded: &[i32],
    log: Option<&Path>,
) -> Evidence {
    let meta = log.and_then(|path| fs::metadata(path).ok());
    let modified = meta
        .as_ref()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64);
    let committed = crate::slots::line(tree, &["show", "-s", "--format=%ct", "HEAD"])
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .map(|s| s.saturating_mul(1000));
    Evidence {
        log: meta.map(|m| m.len()),
        head: crate::slots::line(tree, &["rev-parse", "HEAD"]).ok(),
        cpu: processes.members(tree, launcher, excluded),
        readable: processes.readable,
        since: modified.max(committed),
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
    pub candidate: bool,
    #[serde(default)]
    pub alive: bool,
    #[serde(default)]
    log: Option<u64>,
    #[serde(default)]
    head: Option<String>,
    #[serde(default)]
    cpu: Vec<(i32, u64, u64)>,
}

impl State {
    pub(super) fn begin(claim: &str) -> Self {
        Self {
            claim: claim.to_owned(),
            ..Self::default()
        }
    }

    fn moved(&self, now: &Evidence, elapsed: u64) -> Vec<Kind> {
        let mut kinds = Vec::new();
        if now.log.is_some() && now.log != self.log {
            kinds.push(Kind::Log);
        }
        if now.head.is_some() && now.head != self.head {
            kinds.push(Kind::Head);
        }
        let before: BTreeMap<(i32, u64), u64> = self
            .cpu
            .iter()
            .map(|&(pid, start, ticks)| ((pid, start), ticks))
            .collect();
        let gained: u64 = now
            .cpu
            .iter()
            .map(|(id, &ticks)| ticks.saturating_sub(before.get(id).copied().unwrap_or(0)))
            .sum();
        if gained.saturating_mul(60_000) >= WORK_TICKS_PER_MINUTE.saturating_mul(elapsed.max(1))
            && gained > 0
        {
            kinds.push(Kind::Cpu);
        }
        kinds
    }

    pub(super) fn fold(&mut self, now: &Evidence, time: u64) -> bool {
        let first = self.sampled_at == 0;
        let kinds = if first {
            self.advanced_at = now.since.unwrap_or(0).min(time);
            Vec::new()
        } else {
            self.moved(now, time.saturating_sub(self.sampled_at))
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
        self.log = now.log;
        self.head = now.head.clone();
        self.cpu = now.cpu.iter().map(|(&(p, s), &t)| (p, s, t)).collect();
        self.alive = !now.cpu.is_empty();
        true
    }

    pub(super) fn class(&self, at: u64) -> generated::Progress {
        let prev = if self.candidate {
            generated::Progress::Candidate
        } else {
            generated::Progress::Running
        };
        generated::progress(self.readable, self.advanced_at, at, prev)
    }

    pub(super) fn quiet(&self, now: u64) -> bool {
        !self.readable || self.class(now) == generated::Progress::Candidate
    }

    pub(super) fn stop(&self, now: u64, bound: u64) -> bool {
        self.readable && generated::turn_stop(self.advanced_at, now, bound, self.alive)
    }
}

pub(super) struct Claim<'a> {
    pub token: &'a str,
    pub tree: &'a Path,
    pub record: PathBuf,
    pub launcher: Option<i32>,
    pub excluded: Vec<i32>,
    pub log: Option<PathBuf>,
}

pub(super) fn observe(claim: &Claim, processes: Option<&Processes>, now: u64) -> Result<State> {
    let stored = load(&claim.record, claim.token);
    if let Some(state) = stored
        .as_ref()
        .filter(|s| now < s.sampled_at.saturating_add(SAMPLE_MS))
    {
        return Ok(state.clone());
    }
    let owned;
    let processes = match processes {
        Some(p) => p,
        None => {
            owned = Processes::read();
            &owned
        }
    };
    let sample = evidence(
        processes,
        claim.tree,
        claim.launcher,
        &claim.excluded,
        claim.log.as_deref(),
    );
    crate::slots::with_claim(claim.token, |_| -> Result<State> {
        let mut state =
            load(&claim.record, claim.token).unwrap_or_else(|| State::begin(claim.token));
        if state.fold(&sample, now) {
            save(&claim.record, &state)?;
        }
        Ok(state)
    })?
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::workspace::worker) struct Member {
    pub slot: u64,
    pub agent: Option<String>,
    pub name: Option<String>,
    pub task: Option<String>,
    pub sortie: Option<String>,
    pub kinds: Vec<Kind>,
    pub sampled_at: u64,
    pub advanced_at: u64,
    pub readable: bool,
    pub candidate: bool,
}

pub(super) fn cron_file(tree: &Path, name: &str) -> Option<PathBuf> {
    Some(tree.parent()?.join(name))
}

pub(super) const CRON_RECORD: &str = "cron-progress.json";
pub(super) const CRON_MEMBER: &str = "cron-member.json";

fn pid(text: &str) -> Option<i32> {
    text.trim().parse().ok().filter(|p: &i32| *p > 1)
}

fn describe<'a>(owner: &str, token: &'a str, tree: &'a Path) -> Option<(Claim<'a>, Member)> {
    let member = |agent: Option<String>, name: Option<String>| Member {
        slot: crate::slots::parse_token(token).map_or(0, |(slot, _)| slot as u64),
        agent,
        name,
        task: None,
        sortie: None,
        kinds: Vec::new(),
        sampled_at: 0,
        advanced_at: 0,
        readable: false,
        candidate: false,
    };
    if owner.starts_with("cron2-") {
        let marker: serde_json::Value =
            serde_json::from_slice(&fs::read(cron_file(tree, "cron-wake.json")?).ok()?).ok()?;
        let launcher = fs::read_to_string(cron_file(tree, "cron-wake.group")?)
            .ok()
            .and_then(|t| pid(&t));
        let bound: Option<serde_json::Value> = fs::read(cron_file(tree, CRON_MEMBER)?)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        let mut row = member(owner.rsplit(':').next().map(str::to_owned), None);
        if let Some(bound) = bound.filter(|b| b["claim"] == token) {
            row.task = bound["task"].as_str().map(str::to_owned);
            row.sortie = bound["sortie"].as_str().map(str::to_owned);
        }
        let claim = Claim {
            token,
            tree,
            record: cron_file(tree, CRON_RECORD)?,
            launcher,
            excluded: Vec::new(),
            log: marker["log"].as_str().map(PathBuf::from),
        };
        return Some((claim, row));
    }
    let files = super::window::control(tree).ok()?;
    let record: serde_json::Value =
        serde_json::from_slice(&fs::read(files.join("worker.json")).ok()?).ok()?;
    let mut row = member(
        record["agent"].as_str().map(str::to_owned),
        Some(owner.to_owned()),
    );
    row.task = record["task"].as_str().map(str::to_owned);
    let excluded = fs::read_to_string(files.join("agent"))
        .ok()
        .and_then(|t| pid(&t))
        .into_iter()
        .collect();
    let claim = Claim {
        token,
        tree,
        record: files.join(RECORD),
        launcher: record["pid"].as_i64().and_then(|p| i32::try_from(p).ok()),
        excluded,
        log: None,
    };
    Some((claim, row))
}

pub(in crate::workspace::worker) fn members(now: u64) -> Vec<Member> {
    let Ok(list) = crate::slots::list() else {
        return Vec::new();
    };
    let processes = Processes::read();
    let mut found = Vec::new();
    for slot in list["slots"].as_array().into_iter().flatten() {
        let (Some(owner), Some(tree), Some(token)) = (
            slot["owner"].as_str(),
            slot["tree"].as_str(),
            slot["token"].as_str(),
        ) else {
            continue;
        };
        let Some((claim, mut row)) = describe(owner, token, Path::new(tree)) else {
            continue;
        };
        let Ok(state) = observe(&claim, Some(&processes), now) else {
            continue;
        };
        row.kinds = state.kinds.clone();
        row.sampled_at = state.sampled_at;
        row.advanced_at = state.advanced_at;
        row.readable = state.readable;
        row.candidate = state.candidate;
        found.push(row);
    }
    found
}

pub(crate) fn bind_turn(request: &serde_json::Value, receipt: &serde_json::Value) {
    let Some(path) = std::env::var_os("AC_CRON_MEMBER").map(PathBuf::from) else {
        return;
    };
    let command = &request["command"];
    let sortie = match command["operation"].as_str() {
        Some("take") => receipt["result"]["key"].as_str(),
        Some("report" | "wait") => command["sortie"].as_str(),
        _ => None,
    };
    let (Some(task), Some(sortie)) = (command["task"].as_str(), sortie) else {
        return;
    };
    let _ = write_binding(&path, task, sortie);
}

pub(super) fn write_binding(path: &Path, task: &str, sortie: &str) -> Result<()> {
    if path.file_name().and_then(|n| n.to_str()) != Some(CRON_MEMBER) {
        return Err("Not a cron turn binding".into());
    }
    let marker = path.with_file_name("cron-wake.json");
    let marker: serde_json::Value = serde_json::from_slice(&fs::read(marker)?)?;
    let claim = marker["token"].as_str().ok_or("Cron marker has no claim")?;
    save_json(
        path,
        &serde_json::json!({"claim":claim,"task":task,"sortie":sortie}),
    )
}

fn save_json(path: &Path, value: &serde_json::Value) -> Result<()> {
    let staged = path.with_extension("json.new");
    fs::write(&staged, serde_json::to_vec(value)?)?;
    fs::rename(staged, path)?;
    Ok(())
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
