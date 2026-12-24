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
    connection.set_prepared_statement_cache_capacity(64);
    Ok(connection)
}

type Pair = (rusqlite::Connection, Option<rusqlite::Connection>);

pub fn read_pair(path: &Path) -> rusqlite::Result<Pair> {
    pair_around(path, || {})
}

pub(crate) fn pair_around(path: &Path, mut between: impl FnMut()) -> rusqlite::Result<Pair> {
    let version = |db: &rusqlite::Connection| {
        db.query_row("PRAGMA data_version", [], |row| row.get::<_, i64>(0))
    };
    let begin = "BEGIN; SELECT 1 FROM sqlite_schema LIMIT 1;";
    let mut tries = 3;
    loop {
        let (first, second) = (read_database(path)?, read_database(path)?);
        let before = version(&first)?;
        second.execute_batch(begin)?;
        between();
        first.execute_batch(begin)?;
        tries -= 1;
        if version(&first)? == before {
            return Ok((first, Some(second)));
        } else if tries == 0 {
            return Ok((first, None));
        }
    }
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
    Ok(upgrade(connection, domain, migrations)?.0)
}

pub fn upgrade<'a>(
    connection: &'a mut rusqlite::Connection,
    domain: &str,
    migrations: &[&str],
) -> Result<(rusqlite::Transaction<'a>, usize), Box<dyn std::error::Error>> {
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
    Ok((transaction, version))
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
