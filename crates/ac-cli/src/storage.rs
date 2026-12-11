use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

pub fn create_directory(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}

pub fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn database(path: &Path) -> rusqlite::Result<rusqlite::Connection> {
    let connection = rusqlite::Connection::open(path)?;
    connection.busy_timeout(std::time::Duration::from_secs(5))?;
    connection.execute_batch("PRAGMA foreign_keys = ON; PRAGMA synchronous = FULL;")?;
    Ok(connection)
}

pub fn read_database(path: &Path) -> rusqlite::Result<rusqlite::Connection> {
    let connection =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    connection.busy_timeout(std::time::Duration::from_secs(5))?;
    Ok(connection)
}

pub fn revision(root: &Path) -> io::Result<u32> {
    let path = root.join("journal.sqlite3");
    let mut head = [0; 28];
    read_header(&path, &mut head)?;
    if head[18] == 2 {
        return Err(io::Error::other(
            "A write-ahead journal keeps no change counter",
        ));
    }
    Ok(u32::from_be_bytes([head[24], head[25], head[26], head[27]]))
}

/// Keeps one open descriptor per database file without closing it.
///
/// On Linux, closing any descriptor for a file releases every POSIX lock
/// the process holds on that file, so a short open-then-close read of
/// `journal.sqlite3` would drop the write locks SQLite holds through other
/// handles in the same process. Peers then see an unlocked database and
/// read-only opens fail with READONLY while read-write opens see disk I/O.
/// Reading through a descriptor that stays open avoids the close. The
/// cache holds eight entries; eviction closes the oldest entry, so a
/// process holding more than eight stores can lose locks on the evicted
/// store. The controller holds one store and test servers hold one store
/// per process, so eviction is not reached there. An inode change
/// (restore or replacement) drops the stale descriptor and reopens.
/// After a restore the controller restarts and reopens the current file.
#[cfg(unix)]
fn read_header(path: &Path, head: &mut [u8; 28]) -> io::Result<()> {
    use std::collections::{HashMap, VecDeque};
    use std::os::unix::fs::{FileExt, MetadataExt};
    use std::sync::{Mutex, OnceLock};

    struct Cache {
        files: HashMap<std::path::PathBuf, fs::File>,
        order: VecDeque<std::path::PathBuf>,
    }

    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| {
        Mutex::new(Cache {
            files: HashMap::new(),
            order: VecDeque::new(),
        })
    });
    let mut guard = cache
        .lock()
        .map_err(|e| io::Error::other(format!("revision cache poisoned: {e}")))?;
    let stale = guard.files.get(path).is_some_and(|file| {
        file.metadata()
            .map(|m| (m.dev(), m.ino()))
            .unwrap_or_default()
            != fs::metadata(path)
                .map(|m| (m.dev(), m.ino()))
                .unwrap_or_default()
    });
    if stale {
        guard.files.remove(path);
        guard.order.retain(|p| p != path);
    }
    if !guard.files.contains_key(path) {
        let file = fs::File::open(path)?;
        guard.files.insert(path.to_path_buf(), file);
        guard.order.push_back(path.to_path_buf());
        while guard.order.len() > 8 {
            if let Some(old) = guard.order.pop_front() {
                let _ = guard.files.remove(&old);
            }
        }
    } else {
        guard.order.retain(|p| p != path);
        guard.order.push_back(path.to_path_buf());
    }
    guard.files[path].read_exact_at(head, 0)
}

#[cfg(not(unix))]
fn read_header(path: &Path, head: &mut [u8; 28]) -> io::Result<()> {
    io::Read::read_exact(&mut fs::File::open(path)?, head)
}

pub fn open_regular(
    path: &Path,
    follow_symlink: bool,
) -> Result<fs::File, Box<dyn std::error::Error>> {
    #[cfg(target_os = "linux")]
    let file = {
        use rustix::fs::{Mode, OFlags};
        let mut flags = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC;
        if !follow_symlink {
            flags |= OFlags::NOFOLLOW;
        }
        fs::File::from(rustix::fs::open(path, flags, Mode::empty())?)
    };
    #[cfg(not(target_os = "linux"))]
    let file = {
        if !follow_symlink && path.is_symlink() {
            return Err("Preserved source is a symlink".into());
        }
        fs::File::open(path)?
    };
    if !file.metadata()?.is_file() {
        return Err("Preserved source must be a regular file".into());
    }
    Ok(file)
}

/// Every journal/workspace writer holds this descriptor until all recovery ends.
pub fn writer_lock(root: &Path) -> Result<fs::File, Box<dyn std::error::Error>> {
    create_directory(root)?;
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root.join("controller.lock"))?;
    file.try_lock()
        .map_err(|_| "Store is owned by an active controller or administrative writer")?;
    Ok(file)
}

pub fn transaction<'a>(
    connection: &'a mut rusqlite::Connection,
    domain: &str,
    migrations: &[&str],
) -> Result<rusqlite::Transaction<'a>, Box<dyn std::error::Error>> {
    let transaction =
        connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let version: u32 = transaction.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let version = usize::try_from(version)?;
    if version > migrations.len() {
        return Err(format!("Unsupported {domain} schema version {version}").into());
    }
    for migration in &migrations[version..] {
        transaction.execute_batch(migration)?;
    }
    Ok(transaction)
}

pub(crate) const DIFFERENT_INPUT: &str = "The request key already identifies different input; recover the original or use a new key for new work.";

pub fn replay<T: serde::de::DeserializeOwned>(
    connection: &rusqlite::Connection,
    query: &str,
    key: &str,
    encoded: &str,
) -> Result<Option<T>, Box<dyn std::error::Error>> {
    use rusqlite::OptionalExtension;
    let previous: Option<(String, String)> = connection
        .query_row(query, [key], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()?;
    match previous {
        Some((original, receipt)) if original == encoded => {
            Ok(Some(serde_json::from_str(&receipt)?))
        }
        Some(_) => Err(DIFFERENT_INPUT.into()),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn header(counter: u32) -> [u8; 28] {
        let mut head = [0; 28];
        head[18] = 1;
        head[24..28].copy_from_slice(&counter.to_be_bytes());
        head
    }
    #[test]
    fn revision_is_stable_across_calls_and_roots() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let db = database(&root.join("journal.sqlite3")).unwrap();
        db.execute("CREATE TABLE t(x)", []).unwrap();
        db.execute("INSERT INTO t VALUES (1)", []).unwrap();
        let first = revision(root).unwrap();
        assert_eq!(revision(root).unwrap(), first);
        let dir2 = tempfile::tempdir().unwrap();
        let root2 = dir2.path();
        let db2 = database(&root2.join("journal.sqlite3")).unwrap();
        db2.execute("CREATE TABLE t(x)", []).unwrap();
        let _ = revision(root2).unwrap();
        assert_eq!(revision(root).unwrap(), first);
    }
    #[cfg(unix)]
    #[test]
    fn revision_never_closes_the_database_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("journal.sqlite3"), header(7)).unwrap();
        let held = fs::File::open(root.join("journal.sqlite3")).unwrap();
        held.try_lock().unwrap();
        for _ in 0..3 {
            assert_eq!(revision(root).unwrap(), 7);
        }
        let contender = fs::File::open(root.join("journal.sqlite3")).unwrap();
        assert!(
            contender.try_lock().is_err(),
            "revision must keep the POSIX lock it holds this process under"
        );
    }
    #[cfg(unix)]
    #[test]
    fn revision_reads_the_current_counter() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("journal.sqlite3"), header(7)).unwrap();
        assert_eq!(revision(root).unwrap(), 7);
        fs::write(root.join("journal.sqlite3"), header(9)).unwrap();
        assert_eq!(revision(root).unwrap(), 9);
    }
}
