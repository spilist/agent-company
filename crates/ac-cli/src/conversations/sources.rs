use super::{
    Result,
    generated::{self, Past, StoreAction},
};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

pub const SCHEMA: &str = include_str!("containers.sql");

const REMEDY: &str = "Run `ac conversations migrate-sources STORE --apply` to rebuild a container from original files that still verify, or restore the file from a copy of `sources`.";

pub fn container_path(archive: &Path, id: i64) -> PathBuf {
    archive.join(format!("{id}.container"))
}

pub fn original_path(archive: &Path, digest: &str) -> PathBuf {
    archive.join(format!("{digest}.jsonl"))
}

fn hex(hash: Sha256) -> String {
    hash.finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub struct Hashed {
    pub digest: String,
    /// The digest of the first `mark` bytes, when at least that many were read.
    pub marked: Option<String>,
    pub size: u64,
}

/// Hashes at most `limit` bytes through a fixed buffer, passing each piece to `observe`.
pub fn hash_stream(
    reader: &mut impl Read,
    limit: u64,
    mark: Option<u64>,
    mut observe: impl FnMut(&[u8]) -> Result<()>,
) -> Result<Hashed> {
    let mut hash = Sha256::new();
    let mut marked = (mark == Some(0)).then(|| hex(Sha256::new()));
    let mut buffer = [0u8; 64 * 1024];
    let mut size = 0u64;
    let mut bounded = reader.take(limit);
    loop {
        let read = match bounded.read(&mut buffer) {
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        if read == 0 {
            break;
        }
        let before = size;
        size = size
            .checked_add(read as u64)
            .ok_or("Source size overflow")?;
        match mark.filter(|mark| before < *mark && *mark <= size) {
            Some(mark) => {
                let head = usize::try_from(mark - before)?;
                hash.update(&buffer[..head]);
                marked = Some(hex(hash.clone()));
                hash.update(&buffer[head..read]);
            }
            None => hash.update(&buffer[..read]),
        }
        observe(&buffer[..read])?;
    }
    Ok(Hashed {
        digest: hex(hash),
        marked,
        size,
    })
}

/// One snapshot's bytes: the first `length` bytes of its container, or its own original file.
pub struct Stored {
    file: File,
    path: PathBuf,
    digest: String,
    pub length: u64,
    pub container: Option<i64>,
}

impl Stored {
    /// Streams the snapshot to `observe`; what was observed counts only when this returns `Ok`.
    /// Damage is reported before any error of `observe`, which may only be a symptom of it.
    pub fn verify(mut self, mut observe: impl FnMut(&[u8]) -> Result<()>) -> Result<()> {
        let limit = match self.container {
            Some(_) => self.length,
            None => self.length.saturating_add(1),
        };
        let mut refused = None;
        let hashed = hash_stream(&mut self.file, limit, None, |chunk| {
            if refused.is_none() {
                refused = observe(chunk).err();
            }
            Ok(())
        })?;
        if hashed.size != self.length || hashed.digest != self.digest {
            return Err(format!(
                "{} does not hold snapshot {}: it is damaged or changed while being read. {REMEDY}",
                self.path.display(),
                self.digest
            )
            .into());
        }
        refused.map_or(Ok(()), Err)
    }
}

fn locate(db: &Connection, digest: &str) -> Result<Option<(i64, u64)>> {
    let known: bool = db.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'stored_snapshots')",
        [],
        |row| row.get(0),
    )?;
    if !known {
        return Ok(None);
    }
    let found: Option<(i64, i64)> = db
        .query_row(
            "SELECT container, length FROM stored_snapshots WHERE digest = ?1",
            [digest],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    found
        .map(|(container, length)| Ok((container, u64::try_from(length)?)))
        .transpose()
}

pub fn open_in(db: &Connection, archive: &Path, digest: &str) -> Result<Stored> {
    let (path, length, container) = match locate(db, digest)? {
        Some((container, length)) => (container_path(archive, container), length, Some(container)),
        None => (original_path(archive, digest), 0, None),
    };
    let file = crate::storage::open_regular(&path, true).map_err(|error| {
        format!(
            "{} cannot be opened for snapshot {digest} ({error}). {REMEDY}",
            path.display()
        )
    })?;
    let available = file.metadata()?.len();
    if container.is_some() && available < length {
        return Err(format!(
            "{} is shorter than snapshot {digest}. {REMEDY}",
            path.display()
        )
        .into());
    }
    Ok(Stored {
        file,
        path,
        digest: digest.into(),
        length: if container.is_some() {
            length
        } else {
            available
        },
        container,
    })
}

/// The one reader of preserved source bytes, for the archive and for the journal.
pub fn open_snapshot(root: &Path, digest: &str) -> Result<Stored> {
    if digest.len() != 64 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("A source snapshot is named by its SHA-256 digest".into());
    }
    let archive = root.join("sources");
    let database = root.join("conversations.sqlite3");
    if !database.exists() {
        let db = Connection::open_in_memory()?;
        return open_in(&db, &archive, digest);
    }
    open_in(&crate::storage::read_database(&database)?, &archive, digest)
}

/// The bytes one store action receives, held in memory or in an original snapshot file.
pub enum Incoming<'a> {
    Bytes(&'a [u8]),
    File {
        path: &'a Path,
        length: u64,
        marked: Option<(u64, &'a str)>,
    },
}

impl Incoming<'_> {
    fn length(&self) -> u64 {
        match self {
            Self::Bytes(bytes) => bytes.len() as u64,
            Self::File { length, .. } => *length,
        }
    }

    fn range_digest(&self, start: u64, end: u64) -> Result<String> {
        match self {
            Self::Bytes(bytes) => Ok(crate::storage::digest(
                &bytes[usize::try_from(start)?..usize::try_from(end)?],
            )),
            Self::File { marked, .. } if start == 0 && marked.is_some_and(|(at, _)| at == end) => {
                Ok(marked
                    .map(|(_, digest)| digest.to_owned())
                    .unwrap_or_default())
            }
            Self::File { path, .. } => range_digest(path, start, end),
        }
    }

    fn write_from(&self, start: u64, output: &mut File) -> Result<()> {
        match self {
            Self::Bytes(bytes) => output.write_all(&bytes[usize::try_from(start)?..])?,
            Self::File { path, length, .. } => {
                let mut file = crate::storage::open_regular(path, true)?;
                file.seek(SeekFrom::Start(start))?;
                let copied = std::io::copy(&mut file.take(length - start), output)?;
                if copied != length - start {
                    return Err(format!("{} changed while it was copied", path.display()).into());
                }
            }
        }
        Ok(())
    }
}

/// Container files a transaction created; they are removed unless it reaches its commit.
#[derive(Default)]
pub struct Created {
    paths: Vec<PathBuf>,
}

impl Created {
    pub fn keep(mut self) {
        self.paths.clear();
    }
}

impl Drop for Created {
    fn drop(&mut self) {
        for path in &self.paths {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[derive(Debug)]
pub struct Placement {
    pub action: StoreAction,
    pub container: i64,
    pub added: u64,
    pub apart_from: Option<i64>,
}

pub fn action_name(action: StoreAction) -> &'static str {
    match action {
        StoreAction::Known => "known",
        StoreAction::Refer => "refer",
        StoreAction::Extend => "extend",
        StoreAction::ByLength => "by_length",
        StoreAction::Open => "open",
        StoreAction::Apart => "apart",
        StoreAction::Damaged => "damaged",
    }
}

pub fn range_digest(path: &Path, start: u64, end: u64) -> Result<String> {
    let mut file = crate::storage::open_regular(path, true)?;
    file.seek(SeekFrom::Start(start))?;
    let hashed = hash_stream(&mut file, end - start, None, |_| Ok(()))?;
    if hashed.size != end - start {
        return Err(format!("{} is shorter than its record. {REMEDY}", path.display()).into());
    }
    Ok(hashed.digest)
}

/// Whether the shorter of a container's recorded bytes and the incoming bytes is a prefix of the
/// longer; the container is read only when the incoming bytes are shorter than it.
pub fn agrees(
    archive: &Path,
    container: i64,
    stored: u64,
    stored_digest: &str,
    digest: &str,
    incoming: &Incoming,
) -> Result<bool> {
    if incoming.length() >= stored {
        Ok(incoming.range_digest(0, stored)? == stored_digest)
    } else {
        let path = container_path(archive, container);
        Ok(range_digest(&path, 0, incoming.length())? == digest)
    }
}

pub fn container(db: &Connection, id: i64) -> Result<(u64, String)> {
    let (length, digest): (i64, String) = db.query_row(
        "SELECT length, digest FROM containers WHERE id = ?1",
        [id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok((u64::try_from(length)?, digest))
}

fn available(path: &Path) -> Result<u64> {
    match std::fs::metadata(path) {
        Ok(found) => Ok(found.len()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(0),
        Err(error) => Err(error.into()),
    }
}

/// A number above every container row and every container file, so no file is ever reused.
fn fresh(db: &Connection, archive: &Path) -> Result<i64> {
    let mut highest: i64 =
        db.query_row("SELECT coalesce(max(id), 0) FROM containers", [], |row| {
            row.get(0)
        })?;
    for entry in std::fs::read_dir(archive)? {
        let name = entry?.file_name();
        if let Some(number) = name
            .to_str()
            .and_then(|name| name.strip_suffix(".container"))
            .and_then(|number| number.parse::<i64>().ok())
        {
            highest = highest.max(number);
        }
    }
    highest
        .checked_add(1)
        .ok_or_else(|| "No container number is left above the highest container file".into())
}

/// Applies the store action inside the caller's write transaction, syncing bytes before their rows.
pub fn store(
    db: &Connection,
    archive: &Path,
    target: Option<i64>,
    digest: &str,
    incoming: &Incoming,
    created: &mut Created,
) -> Result<Placement> {
    if let Some((container, _)) = locate(db, digest)? {
        let action = generated::store_action(true, target.is_some(), 0, 0, false, Past::Nothing);
        return Ok(Placement {
            action,
            container,
            added: 0,
            apart_from: None,
        });
    }
    let length = incoming.length();
    let held = target
        .map(|id| container(db, id).map(|(stored, digest)| (id, stored, digest)))
        .transpose()?;
    let (stored, agreed, past, on_disk) = match &held {
        Some((id, stored, stored_digest)) => {
            let path = container_path(archive, *id);
            let on_disk = available(&path)?;
            let end = on_disk.min(length);
            let tail = end <= *stored
                || range_digest(&path, *stored, end)? == incoming.range_digest(*stored, end)?;
            let past = generated::past_of(on_disk, *stored, tail);
            let agreed = past != Past::Missing
                && agrees(archive, *id, *stored, stored_digest, digest, incoming)?;
            (*stored, agreed, past, on_disk)
        }
        None => (0, false, Past::Nothing, 0),
    };
    let action = generated::store_action(false, held.is_some(), stored, length, agreed, past);
    let record = |container: i64| {
        db.execute(
            "INSERT INTO stored_snapshots (digest, container, length) VALUES (?1, ?2, ?3)",
            params![digest, container, i64::try_from(length)?],
        )?;
        Result::Ok(())
    };
    let (container, added, apart_from) = match (action, held) {
        (StoreAction::Refer | StoreAction::ByLength, Some((id, ..))) => {
            record(id)?;
            (id, 0, None)
        }
        (StoreAction::Extend, Some((id, ..))) => {
            let start = on_disk.min(length);
            let mut file = OpenOptions::new()
                .write(true)
                .open(container_path(archive, id))?;
            file.seek(SeekFrom::Start(start))?;
            incoming.write_from(start, &mut file)?;
            file.sync_all()?;
            db.execute(
                "UPDATE containers SET length = ?2, digest = ?3 WHERE id = ?1",
                params![id, i64::try_from(length)?, digest],
            )?;
            record(id)?;
            (id, length - start, None)
        }
        (StoreAction::Open | StoreAction::Apart, held) => {
            let earlier = held
                .filter(|_| action == StoreAction::Apart)
                .map(|(id, ..)| id);
            let id = fresh(db, archive)?;
            db.execute(
                "INSERT INTO containers (id, length, digest, apart_from) VALUES (?1, ?2, ?3, ?4)",
                params![id, i64::try_from(length)?, digest, earlier],
            )?;
            let path = container_path(archive, id);
            let mut file = create(&path, true)?;
            created.paths.push(path);
            incoming.write_from(0, &mut file)?;
            file.sync_all()?;
            File::open(archive)?.sync_all()?;
            record(id)?;
            (id, length, earlier)
        }
        (StoreAction::Damaged, Some((id, ..))) => {
            return Err(format!(
                "{} is shorter than its record ({on_disk} of {stored} bytes). {REMEDY}",
                container_path(archive, id).display()
            )
            .into());
        }
        _ => return Err("A store action needs the container it was decided for".into()),
    };
    Ok(Placement {
        action,
        container,
        added,
        apart_from,
    })
}

/// Stores every snapshot of one source that still lives in its own file, oldest first.
pub fn adopt(
    db: &Connection,
    archive: &Path,
    source: &str,
    created: &mut Created,
) -> Result<Vec<(String, Placement)>> {
    let mut pending = db.prepare(
        "SELECT s.rowid, s.digest, s.source_bytes FROM snapshots s
         LEFT JOIN stored_snapshots l ON l.digest = s.digest
         WHERE s.original_path = ?1 AND l.digest IS NULL ORDER BY s.rowid",
    )?;
    let pending = pending
        .query_map([source], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut placed = Vec::new();
    for (row, digest, bytes) in pending {
        let target: Option<i64> = db
            .query_row(
                "SELECT l.container FROM snapshots s JOIN stored_snapshots l ON l.digest = s.digest
                 WHERE s.original_path = ?1 ORDER BY s.rowid > ?2, abs(s.rowid - ?2) LIMIT 1",
                params![source, row],
                |found| found.get(0),
            )
            .optional()?;
        let expected = Some(u64::try_from(bytes)?);
        let placement = adopt_file(db, archive, target, &digest, expected, created)?;
        placed.push((digest, placement));
    }
    Ok(placed)
}

/// Checks that an original snapshot file has the digest in its name and returns its length.
pub fn checked_original(
    archive: &Path,
    digest: &str,
    mark: Option<u64>,
) -> Result<(u64, Option<String>)> {
    let path = original_path(archive, digest);
    let mut file = crate::storage::open_regular(&path, true)?;
    let length = file.metadata()?.len();
    let hashed = hash_stream(&mut file, length.saturating_add(1), mark, |_| Ok(()))?;
    if hashed.digest != digest || hashed.size != length {
        return Err(format!(
            "{} does not have the digest in its name; restore it before migrating",
            path.display()
        )
        .into());
    }
    Ok((length, hashed.marked))
}

pub fn adopt_file(
    db: &Connection,
    archive: &Path,
    target: Option<i64>,
    digest: &str,
    expected: Option<u64>,
    created: &mut Created,
) -> Result<Placement> {
    let path = original_path(archive, digest);
    let stored = target.map(|id| container(db, id)).transpose()?;
    let mark = stored.as_ref().map(|(stored, _)| *stored);
    let (length, marked) = checked_original(archive, digest, mark)?;
    if expected.is_some_and(|bytes| bytes != length) {
        return Err(format!(
            "{} does not have the length its snapshot row records; restore it before migrating",
            path.display()
        )
        .into());
    }
    let incoming = Incoming::File {
        path: &path,
        length,
        marked: mark.zip(marked.as_deref()),
    };
    store(db, archive, target, digest, &incoming, created)
}

fn create(path: &Path, new: bool) -> std::io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(new).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

/// Writes a container's first bytes again from the longest original of its snapshots that still
/// verifies, and returns how many bytes that is.
pub fn rebuild(db: &Connection, archive: &Path, id: i64) -> Result<u64> {
    let snapshots = db
        .prepare("SELECT digest, length FROM stored_snapshots WHERE container = ?1")?
        .query_map([id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut originals = Vec::new();
    for (digest, length) in &snapshots {
        let length = u64::try_from(*length)?;
        let verifies =
            checked_original(archive, digest, None).is_ok_and(|(found, _)| found == length);
        originals.push((length, verifies));
    }
    let chosen = generated::rebuild_from(&originals)
        .ok_or("no original file of its snapshots still verifies")?;
    let (digest, _) = snapshots
        .iter()
        .zip(&originals)
        .find(|(_, original)| **original == (chosen, true))
        .map(|(snapshot, _)| snapshot)
        .ok_or("the chosen original is not one of the container's snapshots")?;
    let incoming = Incoming::File {
        path: &original_path(archive, digest),
        length: chosen,
        marked: None,
    };
    let mut file = create(&container_path(archive, id), false)?;
    incoming.write_from(0, &mut file)?;
    file.sync_all()?;
    File::open(archive)?.sync_all()?;
    Ok(chosen)
}

#[cfg(test)]
mod tests;
