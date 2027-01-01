use ac_agents::usage::{
    FileFingerprint, KnownFile, SubagentExpected, file_identity, file_mtime_ns,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Cursor {
    pub(super) offset: u64,
    pub(super) high: [u64; 4],
    pub(super) missing: [bool; 4],
    pub(super) model: String,
    pub(super) provider: String,
    pub(super) gaps: bool,
    #[serde(default)]
    pub(super) open_calls: BTreeSet<String>,
    #[serde(default)]
    pub(super) open_expectations: BTreeMap<String, SubagentExpected>,
    #[serde(default)]
    pub(super) file_size: Option<u64>,
    #[serde(default)]
    pub(super) file_mtime_ns: Option<i64>,
    #[serde(default)]
    pub(super) file_dev: Option<u64>,
    #[serde(default)]
    pub(super) file_ino: Option<u64>,
    #[serde(default)]
    pub(super) file_path: Option<String>,
    #[serde(skip)]
    pub(super) pending: bool,
}

impl Cursor {
    pub(super) fn skip_record(&mut self) {
        self.gaps = true;
        self.missing = [true; 4];
    }

    pub(super) fn fingerprint(&self) -> Option<FileFingerprint> {
        Some(FileFingerprint {
            size: self.file_size?,
            mtime_ns: self.file_mtime_ns?,
            identity: self.file_dev.zip(self.file_ino),
        })
    }

    pub(super) fn known_file(&self) -> Option<KnownFile> {
        Some(KnownFile {
            path: PathBuf::from(self.file_path.as_ref()?),
            fingerprint: self.fingerprint()?,
        })
    }

    pub(super) fn record_file(&mut self, path: &Path, meta: &fs::Metadata) {
        self.file_size = Some(meta.len());
        self.file_mtime_ns = file_mtime_ns(meta);
        let identity = file_identity(meta);
        self.file_dev = identity.map(|(dev, _)| dev);
        self.file_ino = identity.map(|(_, ino)| ino);
        self.file_path = Some(path.to_string_lossy().into_owned());
    }

    pub(super) fn replaced(&self, meta: &fs::Metadata) -> bool {
        matches!(
            (self.file_dev.zip(self.file_ino), file_identity(meta)),
            (Some(saved), Some(current)) if saved != current
        )
    }

    pub(super) fn unchanged(&self, path: &Path, current: Option<&FileFingerprint>) -> bool {
        let (Some(saved), Some(current)) = (self.fingerprint(), current) else {
            return false;
        };
        !self.pending
            && self.offset == current.size
            && saved.matches(current)
            && self.file_path.as_deref() == Some(path.to_string_lossy().as_ref())
    }
}
