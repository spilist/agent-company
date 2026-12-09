use super::{Event, Result};
use crate::storage::digest;
use ac_agents::Lineage;
use serde_json::Value;
use std::{fs::File, io::Read, path::Path};

pub struct Snapshot {
    pub agent: String,
    pub path: String,
    pub digest: String,
    pub bytes: Vec<u8>,
    pub consumed: usize,
    pub records: Vec<RecordPosition>,
    pub session: String,
    pub lineage: Lineage,
    pub events: Vec<(usize, Event)>,
}

pub struct RecordPosition {
    pub ordinal: Option<u64>,
    pub end: usize,
    pub rollback: bool,
}

impl Snapshot {
    /// Reads a stable JSONL snapshot; the adapter `name` supplies the provider's identity and events.
    pub fn read(name: &str, path: &Path) -> Result<Self> {
        let agent = ac_agents::agent(name).ok_or_else(|| format!("unknown agent {name}"))?;
        let mut source = File::open(path)?;
        let before = source.metadata()?;
        if !before.is_file() {
            return Err(format!("a {name} log must be a regular file").into());
        }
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
        let mut session = None;
        let mut consumed = 0;
        let mut records = Vec::new();
        let mut first = None;
        let mut events = Vec::new();
        for (index, line) in bytes.split_inclusive(|byte| *byte == b'\n').enumerate() {
            if !line.ends_with(b"\n") {
                break;
            }
            let record: Value = match serde_json::from_slice(line) {
                Ok(value) => value,
                Err(error) => {
                    return Err(
                        format!("{}:{}: invalid JSON: {error}", path.display(), index + 1).into(),
                    );
                }
            };
            let decoded = agent
                .decode(&record)
                .map_err(|error| format!("{}:{}: {error}", path.display(), index + 1))?;
            if let Some(id) = decoded.session {
                if session.as_ref().is_some_and(|previous| *previous != id) {
                    return Err(
                        format!("a {name} log must contain only one session identity").into(),
                    );
                }
                session = Some(id);
            }
            if let Some(event) = decoded.event {
                events.push((index + 1, event));
            }
            consumed += line.len();
            records.push(RecordPosition {
                ordinal: decoded.ordinal,
                end: consumed,
                rollback: decoded.rollback,
            });
            if index == 0 {
                first = Some(record);
            }
        }
        let session = session
            .ok_or_else(|| format!("the {name} log has no complete session identity record"))?;
        let path = path.canonicalize()?.to_string_lossy().into_owned();
        Ok(Self {
            agent: name.into(),
            lineage: agent.lineage(&path, &session, first.as_ref()),
            path,
            digest: digest(&bytes),
            bytes,
            consumed,
            records,
            session,
            events,
        })
    }
}
