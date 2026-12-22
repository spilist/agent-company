use crate::{conversations, storage::digest};
use serde::Serialize;
use std::{
    collections::HashMap,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, mpsc},
    time::{Duration, Instant, SystemTime},
};

type Stamp = (u64, Option<SystemTime>);
type Key = (PathBuf, String);
const RETRY: Duration = Duration::from_secs(10);

fn retry_due(at: Option<Instant>, now: Instant) -> bool {
    at.is_none_or(|at| now.saturating_duration_since(at) >= RETRY)
}

#[derive(Default)]
struct Attempt {
    path: PathBuf,
    observed: Option<Stamp>,
    imported: Option<Stamp>,
    retry: bool,
    busy: bool,
    at: Option<Instant>,
}

static TRIED: LazyLock<Mutex<HashMap<Key, Attempt>>> = LazyLock::new(Default::default);

fn stamp(path: &Path) -> Option<Stamp> {
    std::fs::metadata(path)
        .ok()
        .filter(|m| m.is_file())
        .map(|m| (m.len(), m.modified().ok()))
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Log {
    Matches,
    Changed,
    Unverified,
    Unlocated,
}

pub(super) struct Head {
    pub digest: String,
    pub source_bytes: u64,
    pub consumed: u64,
}

pub(super) fn changed(root: &Path) -> Vec<String> {
    let tried = TRIED.lock().unwrap_or_else(|e| e.into_inner());
    tried
        .iter()
        .filter(|((store, _), a)| {
            store == root
                && !a.busy
                && (a.observed != stamp(&a.path) || (a.retry && retry_due(a.at, Instant::now())))
        })
        .map(|((_, session), _)| session.clone())
        .collect()
}

pub struct Budget {
    remaining: u64,
    read: u64,
    wait: Duration,
}

impl Default for Budget {
    fn default() -> Self {
        Self::with(1024 * 1024, Duration::from_millis(250))
    }
}

impl Budget {
    pub fn with(bytes: u64, wait: Duration) -> Self {
        Self {
            remaining: bytes,
            read: 0,
            wait,
        }
    }

    #[cfg(test)]
    pub fn read(&self) -> u64 {
        self.read
    }

    pub(super) fn spend(&mut self, bytes: u64) -> bool {
        let Some(left) = self.remaining.checked_sub(bytes) else {
            return false;
        };
        self.remaining = left;
        self.read += bytes;
        true
    }
}

#[derive(Clone)]
pub(super) struct Watch {
    key: Key,
    path: PathBuf,
    observed: Option<Stamp>,
    inline: bool,
    trusted: bool,
    imported: bool,
    replaced: bool,
}

impl Watch {
    pub fn new(root: &Path, session: &str, path: &Path, budget: &mut Budget) -> Self {
        let observed = stamp(path);
        let inline = observed.filter(|(len, _)| *len <= budget.remaining);
        let key = (root.to_owned(), session.to_owned());
        let trusted = observed.is_some()
            && TRIED
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&key)
                .is_some_and(|a| a.path == path && a.imported == observed);
        Self {
            key,
            path: path.to_owned(),
            observed,
            inline: inline.is_some(),
            trusted,
            imported: false,
            replaced: false,
        }
    }

    pub fn log(&mut self, head: Option<&Head>, budget: &mut Budget) -> Log {
        let Some(length) = self.length() else {
            return Log::Unlocated;
        };
        let Some(head) = head else {
            return Log::Unverified;
        };
        let state = if length < head.source_bytes {
            Log::Changed
        } else if self.imported && head.source_bytes == length {
            Log::Matches
        } else if self.inline {
            if !budget.spend(head.source_bytes) {
                Log::Unverified
            } else {
                match prefix_digest(&self.path, head.source_bytes) {
                    Some(found) if found == head.digest => Log::Matches,
                    Some(_) => Log::Changed,
                    None => Log::Unverified,
                }
            }
        } else if self.trusted {
            Log::Matches
        } else {
            Log::Unverified
        };
        self.replaced = state == Log::Changed;
        state
    }

    pub fn imported(&mut self) {
        self.imported = true;
    }

    pub fn length(&self) -> Option<u64> {
        self.observed.map(|(len, _)| len)
    }
    pub fn inline(&self) -> bool {
        self.inline
    }

    pub fn refresh(&mut self, agent: &str, needed: bool, budget: &mut Budget) -> bool {
        let mut tried = TRIED.lock().unwrap_or_else(|e| e.into_inner());
        let a = tried.entry(self.key.clone()).or_default();
        if a.path != self.path {
            *a = Attempt {
                path: self.path.clone(),
                ..Default::default()
            };
        }
        if a.busy {
            return false;
        }
        a.observed = self.observed;
        a.retry = needed && (self.replaced || self.observed != a.imported);
        if !a.retry || self.observed.is_none() || !retry_due(a.at, Instant::now()) {
            return false;
        }
        let (done, finished) = mpsc::channel();
        let wait = self.inline;
        if QUEUE
            .try_send(Job {
                watch: self.clone(),
                agent: agent.to_owned(),
                done,
            })
            .is_err()
        {
            return false;
        }
        a.busy = true;
        drop(tried);
        #[cfg(unix)]
        if let Some(path) = std::env::var_os("AC_TERMINAL_ADMISSION_FIXTURE")
            && let Ok(socket) = std::os::unix::net::UnixDatagram::unbound()
            && socket.set_nonblocking(true).is_ok()
        {
            let _ = socket.send_to(self.key.1.as_bytes(), path);
        }
        if !wait {
            return false;
        }
        let start = Instant::now();
        let ok = finished.recv_timeout(budget.wait).unwrap_or(false);
        budget.wait = budget.wait.saturating_sub(start.elapsed());
        ok
    }
}

struct Job {
    watch: Watch,
    agent: String,
    done: mpsc::Sender<bool>,
}

static QUEUE: LazyLock<mpsc::SyncSender<Job>> = LazyLock::new(|| {
    let (send, receive) = mpsc::sync_channel::<Job>(32);
    std::thread::spawn(move || {
        for Job { watch, agent, done } in receive {
            let imported =
                conversations::import(&agent, &watch.key.0, std::slice::from_ref(&watch.path));
            if imported.is_err() {
                let _ = writeln!(
                    std::io::stderr(),
                    "ac terminal import failed session={:?}",
                    watch.key.1
                );
            }
            let ok = imported.is_ok();
            let mut tried = TRIED.lock().unwrap_or_else(|e| e.into_inner());
            let a = tried.get_mut(&watch.key).unwrap();
            if a.path != watch.path {
                continue;
            }
            a.busy = false;
            a.retry = !ok;
            a.at = Some(Instant::now());
            if ok {
                a.imported = watch.observed;
            }
            let _ = done.send(ok);
        }
    });
    send
});

fn prefix_digest(path: &Path, bytes: u64) -> Option<String> {
    let mut found = Vec::with_capacity(usize::try_from(bytes).ok()?);
    std::fs::File::open(path)
        .ok()?
        .take(bytes)
        .read_to_end(&mut found)
        .ok()?;
    (found.len() as u64 == bytes).then(|| digest(&found))
}

#[cfg(test)]
mod retry_tests {
    use super::*;

    #[test]
    fn retry_becomes_due_at_ten_seconds() {
        let start = Instant::now();
        assert!(retry_due(None, start));
        assert!(!retry_due(
            Some(start),
            start + Duration::from_secs(10) - Duration::from_nanos(1)
        ));
        assert!(retry_due(Some(start), start + Duration::from_secs(10)));
    }

    #[test]
    fn a_read_waits_a_quarter_second_for_its_imports() {
        assert_eq!(Budget::default().wait, Duration::from_millis(250));
        assert_eq!(Budget::default().remaining, 1024 * 1024);
        let dir = tempfile::tempdir().unwrap();
        for (kib, inline) in [(600, true), (1100, false)] {
            let path = dir.path().join(format!("{kib}.jsonl"));
            std::fs::File::create(&path)
                .unwrap()
                .set_len(kib * 1024)
                .unwrap();
            let mut budget = Budget::default();
            let watch = Watch::new(dir.path(), "s", &path, &mut budget);
            assert_eq!(watch.inline(), inline, "{kib} KiB");
        }
    }
}
