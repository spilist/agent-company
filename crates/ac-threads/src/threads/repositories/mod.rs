//! The repositories of the company: each has a record in the store, a short name and a remote, and
//! each machine says where it keeps the checkout in a file of its own, because a path is the
//! machine's fact and never the store's.

use super::{Result, types::Request};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

// The generated file-component rule is used only by the Linux file browser.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub mod generated;
pub mod placement;

/// A repository as the store records it.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Repository {
    pub slug: String,
    pub remote: Option<String>,
    pub actor: String,
    pub reason: String,
    pub recorded_at: String,
}

/// A repository as the page shows it: the record, and what this host can read of its checkout.
#[derive(Debug, Serialize)]
pub struct Shown {
    #[serde(flatten)]
    pub record: Repository,
    /// Whether this host maps the slug to a folder that exists.
    pub checkout: bool,
    /// The areas the checkout's `docs/Areas.yaml` names; none when the checkout or the file is absent.
    pub areas: Vec<Area>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Area {
    pub id: String,
    pub name: String,
}

#[derive(Deserialize)]
struct Areas {
    areas: Vec<Area>,
}

pub fn task_repository(db: &Connection, task: &Value) -> Result<String> {
    let mission = task["mission"].as_str().ok_or("Task mission missing")?;
    let document: String = db.query_row(
        "SELECT document FROM missions WHERE id=?1",
        [mission],
        |r| r.get(0),
    )?;
    let mission: Value = serde_json::from_str(&document)?;
    let named = |v: &Value| v.as_str().map(str::to_owned);
    Ok(generated::repository_of(
        &named(&task["repository"]),
        &named(&mission["repository"]),
    ))
}

#[derive(Default)]
pub struct TaskRepositories {
    missions: Option<std::collections::HashMap<String, Option<String>>>,
}

impl TaskRepositories {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn resolve(&mut self, db: &Connection, task: &Value) -> Result<String> {
        if let Some(slug) = task["repository"].as_str() {
            return Ok(slug.to_owned());
        }
        let mission = task["mission"].as_str().ok_or("Task mission missing")?;
        if self.missions.is_none() {
            let mut stmt = db.prepare(
                "SELECT id, CASE WHEN json_type(document, '$.repository') = 'text' THEN document->>'$.repository' END FROM missions",
            )?;
            let mut rows = stmt.query([])?;
            let mut map = std::collections::HashMap::new();
            while let Some(row) = rows.next()? {
                map.insert(row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?);
            }
            self.missions = Some(map);
        }
        let mission_repo = self
            .missions
            .as_ref()
            .and_then(|map| map.get(mission))
            .ok_or("Mission not found")?;
        Ok(generated::repository_of(&None, mission_repo))
    }
}

/// The file that maps slugs to checkouts on this host: `AC_REPOSITORIES`, else
/// `~/.config/agent-company/repositories.json`, a JSON object of slug to absolute path.
pub fn host_file() -> Option<PathBuf> {
    std::env::var_os("AC_REPOSITORIES")
        .filter(|named| !named.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .map(|home| Path::new(&home).join(".config/agent-company/repositories.json"))
        })
}

/// The checkouts this host knows, by slug; a missing or unreadable file knows none.
pub fn checkouts() -> BTreeMap<String, PathBuf> {
    host_file()
        .and_then(|file| std::fs::read_to_string(file).ok())
        .and_then(|text| serde_json::from_str::<BTreeMap<String, PathBuf>>(&text).ok())
        .unwrap_or_default()
}

/// The folder this host keeps a repository's checkout in, if it maps the slug to a folder.
pub fn checkout(slug: &str) -> Option<PathBuf> {
    checkouts().remove(slug).and_then(|path| resolve(&path))
}

fn resolve(path: &Path) -> Option<PathBuf> {
    path.canonicalize().ok().filter(|path| path.is_dir())
}

/// The areas a checkout names in `docs/Areas.yaml`; a checkout without the file has none.
pub fn areas(slug: &str) -> Vec<Area> {
    checkout(slug)
        .as_deref()
        .map(read_areas)
        .unwrap_or_default()
}

fn read_areas(root: &Path) -> Vec<Area> {
    let mut areas = std::fs::read_to_string(root.join("docs/Areas.yaml"))
        .ok()
        .and_then(|text| serde_saphyr::from_str::<Areas>(&text).ok())
        .map(|found| found.areas)
        .unwrap_or_default();
    let ids: Vec<_> = areas.iter().map(|area| area.id.clone()).collect();
    areas.retain(|area| !area.id.trim().is_empty() && generated::listed_area(&area.id, &ids));
    areas
}

pub(crate) fn all(db: &Connection) -> Result<Vec<Repository>> {
    let mut found = db
        .prepare("SELECT document FROM workspace_repositories ORDER BY rowid")?
        .query_map([], |row| row.get::<_, String>(0))?
        .map(|text| Ok(serde_json::from_str(&text?)?))
        .collect::<Result<Vec<Repository>>>()?;
    // The home repository leads, then the others in the order they were registered.
    found.sort_by_key(|record| record.slug != generated::home());
    Ok(found)
}

type CatalogStamp<'a> = (&'a Path, Option<(u64, Option<std::time::SystemTime>)>);

pub struct Observed {
    records: Vec<Repository>,
    checkouts: BTreeMap<String, PathBuf>,
}

impl Observed {
    pub fn read(db: &Connection) -> Result<Self> {
        Ok(Self {
            records: all(db)?,
            checkouts: checkouts(),
        })
    }

    pub fn catalog_stamp(&self) -> Vec<CatalogStamp<'_>> {
        self.records
            .iter()
            .filter_map(|repo| self.checkouts.get(&repo.slug))
            .map(|path| {
                let info = std::fs::metadata(path.join("docs/Areas.yaml"))
                    .map(|m| (m.len(), m.modified().ok()))
                    .ok();
                (path.as_path(), info)
            })
            .collect()
    }

    pub fn shown(self) -> Vec<Shown> {
        self.records
            .into_iter()
            .map(|record| {
                let checkout = self
                    .checkouts
                    .get(&record.slug)
                    .and_then(|path| resolve(path));
                Shown {
                    checkout: checkout.is_some(),
                    areas: checkout.as_deref().map(read_areas).unwrap_or_default(),
                    record,
                }
            })
            .collect()
    }
}

pub fn exists(db: &Connection, slug: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_repositories WHERE slug=?1)",
        [slug],
        |row| row.get(0),
    )?)
}

/// A repository an operation names, which must be registered.
pub fn require(db: &Connection, named: &Option<String>) -> Result<()> {
    match named {
        Some(slug) if !exists(db, slug)? => Err(format!(
            "Repository {slug} is not registered; the commander or main registers it with the repository operation"
        )
        .into()),
        _ => Ok(()),
    }
}

/// Registers a repository: its slug and, if it has one, its Git remote.
pub(crate) fn register(
    db: &Connection,
    request: &Request,
    slug: &str,
    remote: &Option<String>,
    reason: &str,
    at: &str,
) -> Result<Value> {
    if !generated::slug(ac_agents::provider::generated::provider_kind(slug), slug)
        || slug.len() > 32
    {
        return Err("A repository's slug is 1 to 32 lowercase letters, digits and single hyphens that begin with a letter, and is not other, design or api".into());
    }
    super::types::nonblank(reason, "Repository reason")?;
    if let Some(remote) = remote {
        super::types::nonblank(remote, "Repository remote")?;
    }
    if exists(db, slug)? {
        return Err(format!("Repository {slug} is already registered").into());
    }
    let document =
        json!({"slug":slug,"remote":remote,"actor":request.actor,"reason":reason,"recorded_at":at});
    db.execute(
        "INSERT INTO workspace_repositories(slug,document) VALUES (?1,?2)",
        params![slug, document.to_string()],
    )?;
    Ok(document)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_repositories_matches_single_lookup_and_falls_back_to_home() -> Result<()> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(
            "CREATE TABLE missions(id TEXT PRIMARY KEY, document TEXT);
             INSERT INTO missions VALUES('m1', '{\"id\":\"m1\",\"repository\":\"app\"}');
             INSERT INTO missions VALUES('m2', '{\"id\":\"m2\"}');",
        )?;
        let mut batched = TaskRepositories::new();
        for (task, expected) in [
            (json!({"mission": "m1", "repository": "direct"}), "direct"),
            (json!({"mission": "m1"}), "app"),
            (json!({"mission": "m2"}), "ac"),
        ] {
            assert_eq!(batched.resolve(&db, &task)?, expected);
            assert_eq!(task_repository(&db, &task)?, expected);
        }
        assert!(
            batched
                .resolve(&db, &json!({"mission": "missing"}))
                .is_err()
        );
        Ok(())
    }
}
