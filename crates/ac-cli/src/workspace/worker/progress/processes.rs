use super::Evidence;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

type Id = (i32, u64);

#[derive(Debug, Clone)]
pub(in crate::workspace::worker) struct Process {
    pub pid: i32,
    pub parent: i32,
    pub start: u64,
    pub ticks: u64,
    pub waited: u64,
    pub ended: bool,
    pub cwd: Option<PathBuf>,
}

pub(in crate::workspace::worker) struct Processes {
    pub list: Vec<Process>,
    pub readable: bool,
    pub complete: bool,
}

impl Processes {
    pub(in crate::workspace::worker) fn read() -> Self {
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
            if !process.ended {
                process.cwd = match fs::read_link(entry.path().join("cwd")) {
                    Ok(cwd) => Some(cwd),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        process.ended = true;
                        None
                    }
                    Err(_) => None,
                };
            }
            list.push(process);
        }
        Self {
            list,
            readable: true,
            complete,
        }
    }

    pub(in crate::workspace::worker) fn complete_for(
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
        let counted = self.usage(tree, launcher, excluded);
        self.complete
            && !self.list.iter().any(|p| {
                p.cwd.is_none()
                    && !p.ended
                    && p.start >= since
                    && !counted.contains_key(&(p.pid, p.start))
            })
    }

    pub(in crate::workspace::worker) fn usage(
        &self,
        tree: &Path,
        launcher: Option<i32>,
        excluded: &[i32],
    ) -> BTreeMap<Id, Usage> {
        let parent: BTreeMap<i32, i32> = self.list.iter().map(|p| (p.pid, p.parent)).collect();
        let agent: BTreeSet<i32> = self
            .list
            .iter()
            .filter(|p| launcher == Some(p.parent))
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
        let inside: BTreeSet<i32> = self
            .list
            .iter()
            .filter(|p| p.cwd.as_ref().is_some_and(|c| c.starts_with(tree)))
            .map(|p| p.pid)
            .collect();
        self.list
            .iter()
            .filter(|p| launcher != Some(p.pid))
            .filter(|p| {
                inside.contains(&p.pid) || (p.ended && inside.contains(&p.parent)) || below(p.pid)
            })
            .map(|p| {
                let usage = Usage {
                    parent: p.parent,
                    own: p.ticks,
                    waited: p.waited,
                    agent: agent.contains(&p.pid),
                    ended: p.ended,
                };
                ((p.pid, p.start), usage)
            })
            .collect()
    }
}

pub(in crate::workspace::worker) fn parse_stat(pid: i32, stat: &str) -> Option<Process> {
    let fields: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
    let state = *fields.first()?;
    if state == "X" {
        return None;
    }
    let number = |index: usize| fields.get(index)?.parse::<u64>().ok();
    Some(Process {
        pid,
        parent: fields.get(1)?.parse().ok()?,
        ticks: number(11)?.checked_add(number(12)?)?,
        waited: number(13)?.checked_add(number(14)?)?,
        ended: state == "Z",
        start: number(19)?,
        cwd: None,
    })
}

/// CPU ticks of one process: its own, and those of ended children it waited for, which
/// include their waited-for children in turn.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(in crate::workspace::worker) struct Usage {
    pub parent: i32,
    pub own: u64,
    pub waited: u64,
    /// The agent itself, whose own ticks are no work.
    pub agent: bool,
    /// Ended but not yet waited for or, in a record, missing from the last listing.
    pub ended: bool,
}

impl Usage {
    fn work(&self) -> u64 {
        self.waited
            .saturating_add(if self.agent { 0 } else { self.own })
    }
}

pub(in crate::workspace::worker) fn used(cpu: &BTreeMap<Id, Usage>) -> u64 {
    cpu.values().filter(|u| !u.agent).map(Usage::work).sum()
}

/// The ticks gained since the record `before`, and the record to keep.
///
/// A process that ended reappears whole in the waited ticks of whoever waited for it, so what
/// the record already holds of it is taken off its nearest surviving ancestor first. What no
/// ancestor has shown yet stays for one more complete listing, since the parent may have been
/// read before the child ended. `since` is the newest process start of a complete previous
/// listing; without it a process not in the record is only a baseline.
pub(in crate::workspace::worker) fn gained(
    before: BTreeMap<Id, Usage>,
    now: &Evidence,
    since: Option<u64>,
) -> (u64, BTreeMap<Id, Usage>) {
    let mut waited: BTreeMap<Id, u64> = now
        .cpu
        .iter()
        .filter_map(|(id, u)| Some((*id, u.waited.saturating_sub(before.get(id)?.waited))))
        .collect();
    let by_pid: BTreeMap<i32, Id> = before.keys().map(|id| (id.0, *id)).collect();
    let mut kept: BTreeMap<Id, Usage> = now
        .cpu
        .iter()
        .map(|(&id, &u)| (id, Usage { ended: false, ..u }))
        .collect();
    for (id, was) in before.iter().filter(|(id, _)| !now.cpu.contains_key(id)) {
        let mut up = was.parent;
        let mut heir = None;
        for _ in 0..64 {
            let Some(next) = by_pid.get(&up) else { break };
            if waited.contains_key(next) {
                heir = waited.get_mut(next);
                break;
            }
            up = before[next].parent;
        }
        let counted = was.own.saturating_add(was.waited);
        let found = heir.map_or(0, |gain| {
            let found = counted.min(*gain);
            *gain -= found;
            found
        });
        let left = counted - found;
        if !now.readable || (left > 0 && !was.ended) {
            let waited = was.waited.min(left);
            let rest = Usage {
                own: left - waited,
                waited,
                ended: true,
                ..*was
            };
            kept.insert(*id, rest);
        }
    }
    let total = now
        .cpu
        .iter()
        .map(|(id, u)| match before.get(id) {
            Some(_) if u.agent => waited[id],
            Some(was) => waited[id].saturating_add(u.own.saturating_sub(was.own)),
            None if since.is_some_and(|newest| id.1 > newest) => u.work(),
            None => 0,
        })
        .sum();
    (total, kept)
}

#[cfg(test)]
#[path = "processes_tests.rs"]
mod tests;
