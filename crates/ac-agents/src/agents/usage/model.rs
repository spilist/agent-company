use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, path::PathBuf};

/// Unix-millisecond spans `[start, end)` in which a session held a role; `None` is still open.
pub type Spans = Vec<(u64, Option<u64>)>;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FileFingerprint {
    pub size: u64,
    pub mtime_ns: i64,
    pub identity: Option<(u64, u64)>,
}

impl FileFingerprint {
    pub fn from_metadata(meta: &std::fs::Metadata) -> Option<Self> {
        Some(Self {
            size: meta.len(),
            mtime_ns: file_mtime_ns(meta)?,
            identity: file_identity(meta),
        })
    }

    pub fn matches(&self, current: &Self) -> bool {
        self.size == current.size
            && self.mtime_ns == current.mtime_ns
            && (current.identity.is_none() || self.identity == current.identity)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KnownFile {
    pub path: PathBuf,
    pub fingerprint: FileFingerprint,
}

pub fn open_regular_fingerprint(
    path: &std::path::Path,
) -> crate::Result<(std::fs::File, std::fs::Metadata, Option<FileFingerprint>)> {
    let file = crate::storage::open_regular(path, false)?;
    let meta = file.metadata()?;
    let fingerprint = FileFingerprint::from_metadata(&meta);
    Ok((file, meta, fingerprint))
}

pub fn open_unchanged_regular(
    path: &std::path::Path,
    expected: &FileFingerprint,
) -> crate::Result<(std::fs::File, std::fs::Metadata, bool)> {
    let (file, meta, current) = open_regular_fingerprint(path)?;
    let unchanged = current
        .as_ref()
        .is_some_and(|current| expected.matches(current));
    Ok((file, meta, unchanged))
}

pub fn file_mtime_ns(meta: &std::fs::Metadata) -> Option<i64> {
    let modified = meta.modified().ok()?;
    match modified.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_nanos()).ok(),
        Err(e) => i64::try_from(e.duration().as_nanos()).ok().map(|n| -n),
    }
}

pub fn file_identity(meta: &std::fs::Metadata) -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some((meta.dev(), meta.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        None
    }
}

/// Direct authority stays separate from the root of the provider's spawn chain.
#[derive(Default)]
pub struct Session {
    pub main: Spans,
    pub work: Spans,
    pub child: bool,
    pub starter: Option<String>,
    pub path: Option<PathBuf>,
    pub known: Option<KnownFile>,
}
pub type Sessions = BTreeMap<(String, String), Session>;

pub type Counts = [Option<u64>; 4];

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SubagentExpected {
    pub mode: String,
    pub agents: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct SubagentResult {
    pub mode: String,
    pub agents: Vec<Option<String>>,
    pub steps: Vec<Option<u64>>,
    pub terminal_failure: bool,
}

impl SubagentResult {
    pub fn completes(&self, expected: &SubagentExpected) -> bool {
        let count = self.agents.len();
        if self.mode != expected.mode
            || count == 0
            || count > expected.agents.len()
            || self
                .agents
                .iter()
                .zip(&expected.agents)
                .any(|(actual, wanted)| actual.as_deref() != Some(wanted))
        {
            return false;
        }
        let ordered_steps = self
            .steps
            .iter()
            .enumerate()
            .all(|(index, step)| *step == Some(u64::try_from(index + 1).unwrap_or(u64::MAX)));
        if expected.mode == "chain" && !ordered_steps {
            return false;
        }
        match expected.mode.as_str() {
            "single" | "parallel" => count == expected.agents.len(),
            "chain" => count == expected.agents.len() || self.terminal_failure,
            _ => false,
        }
    }
}

pub enum Record {
    Provider(String),
    Model(String),
    Cumulative(Counts),
    Message {
        key: String,
        model: String,
        provider: String,
        counts: Counts,
        gap: bool,
        opens: Vec<(String, Option<SubagentExpected>)>,
    },
    Messages {
        call: Option<String>,
        rows: Vec<(String, String, String, Counts, Option<u64>)>,
        gap: bool,
        result: Option<SubagentResult>,
    },
    SubagentStarted(String, Option<SubagentExpected>),
    Gap,
    Skip,
}

pub(super) fn label(v: &Value) -> String {
    v.as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 100
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-/:".contains(&b))
        })
        .unwrap_or("unknown")
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(steps: Vec<Option<u64>>, terminal_failure: bool) -> SubagentResult {
        SubagentResult {
            mode: "chain".into(),
            agents: vec![Some("planner".into()), Some("reviewer".into())],
            steps,
            terminal_failure,
        }
    }

    #[test]
    fn every_chain_requires_consecutive_one_based_steps() {
        let expected = SubagentExpected {
            mode: "chain".into(),
            agents: vec!["planner".into(), "reviewer".into()],
        };
        assert!(result(vec![Some(1), Some(2)], false).completes(&expected));
        for invalid in [
            vec![Some(1), Some(1)],
            vec![None, Some(2)],
            vec![Some(2), Some(1)],
            vec![Some(1), Some(3)],
        ] {
            assert!(
                !result(invalid.clone(), false).completes(&expected),
                "{invalid:?}"
            );
            assert!(!result(invalid, true).completes(&expected));
        }
    }

    #[test]
    fn a_terminally_failed_short_chain_still_requires_ordered_steps() {
        let expected = SubagentExpected {
            mode: "chain".into(),
            agents: vec!["planner".into(), "reviewer".into()],
        };
        let short = result(vec![Some(1)], true);
        assert!(short.completes(&expected));
        assert!(!result(vec![Some(2)], true).completes(&expected));
    }
}
