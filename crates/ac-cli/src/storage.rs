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
    let mut head = [0; 28];
    io::Read::read_exact(
        &mut fs::File::open(root.join("journal.sqlite3"))?,
        &mut head,
    )?;
    if head[18] == 2 {
        return Err(io::Error::other(
            "A write-ahead journal keeps no change counter",
        ));
    }
    Ok(u32::from_be_bytes([head[24], head[25], head[26], head[27]]))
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
