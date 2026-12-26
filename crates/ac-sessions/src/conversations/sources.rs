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

const REMEDY: &str = "Restore the file from a copy of `sources`; `ac conversations migrate-sources STORE --check` then reads everything back.";

pub fn container_path(archive: &Path, id: i64) -> PathBuf {
    archive.join(format!("{id}.container"))
}

pub fn hex(hash: Sha256) -> String {
    hash.finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub struct Hashed {
    pub digest: String,
    pub size: u64,
}

/// Hashes at most `limit` bytes through a fixed buffer, passing each piece to `observe`.
pub fn hash_stream(
    reader: &mut impl Read,
    limit: u64,
    mut observe: impl FnMut(&[u8]) -> Result<()>,
) -> Result<Hashed> {
    let mut hash = Sha256::new();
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
        size = size
            .checked_add(read as u64)
            .ok_or("Source size overflow")?;
        hash.update(&buffer[..read]);
        observe(&buffer[..read])?;
    }
    Ok(Hashed {
        digest: hex(hash),
        size,
    })
}

pub struct Stored {
    file: File,
    path: PathBuf,
    digest: String,
    pub length: u64,
}

impl Stored {
    /// Streams the snapshot to `observe`; what was observed counts only when this returns `Ok`.
    /// Damage is reported before any error of `observe`, which may only be a symptom of it.
    pub fn verify(mut self, mut observe: impl FnMut(&[u8]) -> Result<()>) -> Result<()> {
        let mut refused = None;
        let hashed = hash_stream(&mut self.file, self.length, |chunk| {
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
    let (container, length) =
        locate(db, digest)?.ok_or_else(|| format!("No container holds snapshot {digest}"))?;
    let path = container_path(archive, container);
    let file = crate::storage::open_regular(&path, true).map_err(|error| {
        format!(
            "{} cannot be opened for snapshot {digest} ({error}). {REMEDY}",
            path.display()
        )
    })?;
    if file.metadata()?.len() < length {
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
        length,
    })
}

/// The one reader of preserved source bytes, for the archive and for the journal.
pub fn open_snapshot(root: &Path, digest: &str) -> Result<Stored> {
    if digest.len() != 64 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("A source snapshot is named by its SHA-256 digest".into());
    }
    let db = crate::storage::read_database(&root.join("conversations.sqlite3"))?;
    open_in(&db, &root.join("sources"), digest)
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
    let hashed = hash_stream(&mut file, end - start, |_| Ok(()))?;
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
    incoming: &[u8],
) -> Result<bool> {
    if incoming.len() as u64 >= stored {
        Ok(crate::storage::digest(&incoming[..usize::try_from(stored)?]) == stored_digest)
    } else {
        let path = container_path(archive, container);
        Ok(range_digest(&path, 0, incoming.len() as u64)? == digest)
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
    target: Option<(i64, bool)>,
    digest: &str,
    skipped: usize,
    incoming: &[u8],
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
    let length = (skipped + incoming.len()) as u64;
    let after = |at: u64| Result::Ok(usize::try_from(at)? - skipped);
    let held = target
        .map(|(id, joins)| container(db, id).map(|(stored, digest)| (id, stored, digest, joins)))
        .transpose()?;
    let (stored, agreed, past, on_disk) = match &held {
        Some((id, stored, stored_digest, joins)) => {
            let path = container_path(archive, *id);
            let on_disk = available(&path)?;
            let end = on_disk.min(length);
            let tail = end <= *stored
                || range_digest(&path, *stored, end)?
                    == crate::storage::digest(&incoming[after(*stored)?..after(end)?]);
            let past = generated::past_of(on_disk, *stored, tail);
            let agreed = *joins
                && past != Past::Missing
                && (skipped > 0 || agrees(archive, *id, *stored, stored_digest, digest, incoming)?);
            (*stored, agreed, past, on_disk)
        }
        None => (0, false, Past::Nothing, 0),
    };
    let action = generated::store_action(false, held.is_some(), stored, length, agreed, past);
    if skipped > 0 && action == StoreAction::Apart {
        return Err("Only a whole read can be stored apart".into());
    }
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
            file.write_all(&incoming[after(start)?..])?;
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
            file.write_all(incoming)?;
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

#[cfg(test)]
mod tests;
