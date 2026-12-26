use super::{Event, Result, sources::hex};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::File,
    io::{Read, Seek, SeekFrom},
    os::unix::fs::MetadataExt,
    path::Path,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

const COMPARED_END: usize = 64 * 1024;
const WHOLE_READ: Duration = Duration::from_secs(10 * 60);

pub(super) static EXTENTS: LazyLock<Mutex<HashMap<(String, String), Extent>>> =
    LazyLock::new(Default::default);

#[derive(Clone, Default)]
pub struct Extent {
    pub digest: String,
    pub source_bytes: usize,
    pub consumed: usize,
    pub records: usize,
    pub selected: usize,
    pub(super) whole_due: Option<Instant>,
    session: Option<String>,
    hash: Sha256,
    end: Vec<u8>,
    file: (u64, u64),
}

pub struct Snapshot {
    pub agent: String,
    pub path: String,
    pub session: String,
    pub prior: Extent,
    pub extent: Extent,
    pub added: Vec<u8>,
    pub events: Vec<(usize, Event)>,
}

impl Snapshot {
    pub fn resumed(name: &str, path: &Path) -> Option<Self> {
        let key = (name.into(), path.canonicalize().ok()?.to_str()?.into());
        let extents = EXTENTS.lock().unwrap_or_else(|e| e.into_inner());
        let prior = extents.get(&key)?.clone();
        drop(extents);
        (Instant::now() < prior.whole_due?)
            .then(|| Self::read(name, path, prior).ok())
            .flatten()
    }

    pub fn remember(self) {
        let mut extents = EXTENTS.lock().unwrap_or_else(|e| e.into_inner());
        extents.insert((self.agent, self.path), self.extent);
    }

    /// Reads a stable JSONL snapshot; the adapter `name` supplies the provider's identity and events.
    pub fn read(name: &str, path: &Path, prior: Extent) -> Result<Self> {
        let agent = ac_agents::agent(name).ok_or_else(|| format!("unknown agent {name}"))?;
        let mut source = File::open(path)?;
        let before = source.metadata()?;
        if !before.is_file() {
            return Err(format!("a {name} log must be a regular file").into());
        }
        let from = prior.source_bytes - prior.end.len();
        source.seek(SeekFrom::Start(from as u64))?;
        let mut bytes = Vec::new();
        source.read_to_end(&mut bytes)?;
        let after = source.metadata()?;
        if before.len() != after.len() || before.modified()? != after.modified()? {
            return Err(format!(
                "{} changed while reading; retry the same source",
                path.display()
            )
            .into());
        }
        let file = (before.dev(), before.ino());
        if prior.source_bytes > 0 && (prior.file != file || !bytes.starts_with(&prior.end)) {
            return Err(format!("{} does not continue its last import", path.display()).into());
        }
        let mut session = prior.session.clone();
        let mut consumed = prior.consumed;
        let mut records = prior.records;
        let mut events = Vec::new();
        for line in bytes[consumed - from..].split_inclusive(|byte| *byte == b'\n') {
            if !line.ends_with(b"\n") {
                break;
            }
            records += 1;
            let record: Value = match serde_json::from_slice(line) {
                Ok(value) => value,
                Err(error) => {
                    return Err(
                        format!("{}:{records}: invalid JSON: {error}", path.display()).into(),
                    );
                }
            };
            let decoded = agent
                .decode(&record)
                .map_err(|error| format!("{}:{records}: {error}", path.display()))?;
            if let Some(id) = decoded.session {
                if session.as_ref().is_some_and(|previous| *previous != id) {
                    return Err(
                        format!("a {name} log must contain only one session identity").into(),
                    );
                }
                session = Some(id);
            }
            if let Some(event) = decoded.event {
                events.push((records, event));
            }
            consumed += line.len();
        }
        let known = session
            .clone()
            .ok_or_else(|| format!("the {name} log has no complete session identity record"))?;
        let path = path.canonicalize()?.to_string_lossy().into_owned();
        let source_bytes = from + bytes.len();
        let end = consumed.min(source_bytes.saturating_sub(COMPARED_END));
        let end = bytes[end - from..].to_vec();
        let added = bytes.split_off(prior.end.len());
        let hash = prior.hash.clone().chain_update(&added);
        Ok(Self {
            agent: name.into(),
            path,
            session: known,
            extent: Extent {
                digest: hex(hash.clone()),
                source_bytes,
                consumed,
                records,
                selected: prior.selected + events.len(),
                whole_due: prior.whole_due.or(Instant::now().checked_add(WHOLE_READ)),
                session,
                hash,
                end,
                file,
            },
            prior,
            added,
            events,
        })
    }
}
