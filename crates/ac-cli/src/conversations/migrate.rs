use super::{Result, sources};
use crate::storage;
use rusqlite::{Connection, types::ValueRef};
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[derive(Default, Serialize)]
pub struct Checked {
    pub total: usize,
    pub verified_from_containers: usize,
    pub verified_from_originals: usize,
    pub failed: Vec<Failure>,
}

#[derive(Serialize)]
pub struct Failure {
    pub digest: String,
    pub reason: String,
}

/// One source the journal names; SESSION EVENT SNAPSHOT are the arguments of source-digest.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Citation {
    pub session: Option<String>,
    pub event: Option<String>,
    pub snapshot: String,
}

#[derive(Serialize)]
pub struct Unreferenced {
    pub digest: String,
    pub bytes: u64,
    pub container: Option<i64>,
}

#[derive(Serialize)]
pub struct Named {
    pub name: String,
    pub bytes: u64,
}

#[derive(Default, Serialize)]
pub struct Report {
    pub original_files: usize,
    pub original_bytes: u64,
    pub containers: usize,
    pub container_bytes: u64,
    pub container_file_bytes: u64,
    pub apart: Vec<(i64, i64)>,
    pub snapshots: Checked,
    /// Every digest a container row records, whether or not a snapshot row names it.
    pub stored: Checked,
    pub journal: Checked,
    pub citations: Vec<Citation>,
    /// Original files that no snapshot row names; they are stored and kept like any other.
    pub unreferenced: Vec<Unreferenced>,
    pub other_files: Vec<Named>,
}

impl Report {
    pub fn clean(&self) -> bool {
        self.snapshots.failed.is_empty()
            && self.stored.failed.is_empty()
            && self.journal.failed.is_empty()
    }
}

fn is_digest(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn cite(value: &Value, cited: &mut BTreeSet<Citation>) {
    match value {
        Value::Object(fields) => {
            let text = |name: &str| fields.get(name).and_then(Value::as_str).map(str::to_owned);
            if let Some(snapshot) = text("snapshot").filter(|snapshot| is_digest(snapshot))
                && text("session").as_deref() != Some("ac.workspace")
            {
                cited.insert(Citation {
                    session: text("session"),
                    event: text("event"),
                    snapshot,
                });
            }
            fields.values().for_each(|field| cite(field, cited));
        }
        Value::Array(items) => items.iter().for_each(|item| cite(item, cited)),
        _ => (),
    }
}

/// Every archive snapshot the journal database names; workspace sources are native comments.
pub fn cited(root: &Path) -> Result<BTreeSet<Citation>> {
    let mut cited = BTreeSet::new();
    let path = root.join("journal.sqlite3");
    if !path.exists() {
        return Ok(cited);
    }
    let db = storage::read_database(&path)?;
    let tables = db
        .prepare(
            "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
        )?
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for table in tables {
        let mut query = db.prepare(&format!("SELECT * FROM \"{}\"", table.replace('"', "\"\"")))?;
        let names: Vec<String> = query.column_names().map(str::to_owned).collect();
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let mut fields = serde_json::Map::new();
            for (index, name) in names.iter().enumerate() {
                let ValueRef::Text(text) = row.get_ref(index)? else {
                    continue;
                };
                let text = String::from_utf8_lossy(text);
                if text.starts_with(['{', '['])
                    && let Ok(document) = serde_json::from_str::<Value>(&text)
                {
                    cite(&document, &mut cited);
                }
                fields.insert(name.clone(), Value::String(text.into_owned()));
            }
            cite(&Value::Object(fields), &mut cited);
        }
    }
    Ok(cited)
}

fn digests(db: &Connection, query: &str) -> Result<BTreeSet<String>> {
    Ok(db
        .prepare(query)?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?)
}

fn has_table(db: &Connection, name: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = ?1)",
        [name],
        |row| row.get(0),
    )?)
}

/// Original files by digest, and every other file name in the archive folder, each with its size.
type Listing = (BTreeMap<String, u64>, BTreeMap<String, u64>);

fn list(archive: &Path) -> Result<Listing> {
    let (mut originals, mut others) = (BTreeMap::new(), BTreeMap::new());
    if !archive.exists() {
        return Ok((originals, others));
    }
    for entry in fs::read_dir(archive)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let bytes = entry.metadata()?.len();
        match name.strip_suffix(".jsonl") {
            Some(digest) if is_digest(digest) => originals.insert(digest.to_owned(), bytes),
            _ => others.insert(name, bytes),
        };
    }
    Ok((originals, others))
}

/// Reads every snapshot through the archive's reader; nothing is written.
pub fn check(root: &Path) -> Result<Report> {
    let archive = root.join("sources");
    let db = storage::read_database(&root.join("conversations.sqlite3"))?;
    let (originals, mut others) = list(&archive)?;
    let recorded = digests(&db, "SELECT digest FROM snapshots")?;
    let citations = cited(root)?;
    let journal: BTreeSet<String> = citations
        .iter()
        .map(|citation| citation.snapshot.clone())
        .collect();
    let stored = if has_table(&db, "stored_snapshots")? {
        digests(&db, "SELECT digest FROM stored_snapshots")?
    } else {
        BTreeSet::new()
    };
    let mut report = Report {
        original_files: originals.len(),
        original_bytes: originals.values().sum(),
        ..Report::default()
    };
    if has_table(&db, "containers")? {
        let mut query = db.prepare("SELECT id, length, apart_from FROM containers ORDER BY id")?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let (id, length, apart): (i64, i64, Option<i64>) =
                (row.get(0)?, row.get(1)?, row.get(2)?);
            report.containers += 1;
            report.container_bytes += u64::try_from(length)?;
            report.container_file_bytes += others.remove(&format!("{id}.container")).unwrap_or(0);
            report.apart.extend(apart.map(|earlier| (id, earlier)));
        }
    }
    report.other_files = others
        .into_iter()
        .map(|(name, bytes)| Named { name, bytes })
        .collect();
    let mut results: BTreeMap<&str, std::result::Result<Option<i64>, String>> = BTreeMap::new();
    for digest in recorded
        .iter()
        .chain(&stored)
        .chain(&journal)
        .chain(originals.keys())
    {
        if !results.contains_key(digest.as_str()) {
            let result = sources::open_in(&db, &archive, digest)
                .and_then(|stored| {
                    let container = stored.container;
                    stored.verify(|_| Ok(())).map(|()| container)
                })
                .map_err(|error| error.to_string());
            results.insert(digest, result);
        }
    }
    let summarize = |digests: &BTreeSet<String>| {
        let mut checked = Checked {
            total: digests.len(),
            ..Checked::default()
        };
        for digest in digests {
            match &results[digest.as_str()] {
                Ok(Some(_)) => checked.verified_from_containers += 1,
                Ok(None) => checked.verified_from_originals += 1,
                Err(reason) => checked.failed.push(Failure {
                    digest: digest.clone(),
                    reason: reason.clone(),
                }),
            }
        }
        checked
    };
    report.snapshots = summarize(&recorded);
    report.stored = summarize(&stored);
    report.journal = summarize(&journal);
    report.citations = citations.into_iter().collect();
    for (digest, bytes) in &originals {
        if !recorded.contains(digest) {
            let container = results[digest.as_str()].clone().ok().flatten();
            report.unreferenced.push(Unreferenced {
                digest: digest.clone(),
                bytes: *bytes,
                container,
            });
        }
    }
    Ok(report)
}
