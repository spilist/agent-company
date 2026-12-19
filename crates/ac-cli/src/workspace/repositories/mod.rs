//! The repositories of the company: each has a record in the store, a short name and a remote, and
//! each machine says where it keeps the checkout in a file of its own, because a path is the
//! machine's fact and never the store's.

use super::{Result, types::Request};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;

// The generated file-component rule is used only by the Linux file browser.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub mod generated;
pub(super) mod placement;
pub(super) mod releases;

/// A repository as the store records it.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Repository {
    pub slug: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub release_targets: BTreeMap<String, releases::Target>,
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

/// The file that maps slugs to checkouts on this host: `AC_REPOSITORIES`, else
/// `~/.config/agent-company/repositories.json`, a JSON object of slug to absolute path.
pub fn host_file() -> Option<PathBuf> {
    let explicit = std::env::var_os("AC_REPOSITORIES")
        .filter(|named| !named.is_empty())
        .map(PathBuf::from);
    #[cfg(test)]
    {
        explicit
    }
    #[cfg(not(test))]
    {
        explicit.or_else(|| {
            std::env::var_os("HOME").map(|home| {
                std::path::Path::new(&home).join(".config/agent-company/repositories.json")
            })
        })
    }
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
    checkouts()
        .remove(slug)
        .and_then(|path| path.canonicalize().ok())
        .filter(|path| path.is_dir())
}

/// The areas a checkout names in `docs/Areas.yaml`; a checkout without the file has none.
pub fn areas(slug: &str) -> Vec<Area> {
    let mut areas = checkout(slug)
        .and_then(|root| std::fs::read_to_string(root.join("docs/Areas.yaml")).ok())
        .and_then(|text| serde_saphyr::from_str::<Areas>(&text).ok())
        .map(|found| found.areas)
        .unwrap_or_default();
    let ids: Vec<_> = areas.iter().map(|area| area.id.clone()).collect();
    areas.retain(|area| !area.id.trim().is_empty() && generated::listed_area(&area.id, &ids));
    areas
}

pub fn all(db: &Connection) -> Result<Vec<Repository>> {
    let mut found = db
        .prepare("SELECT document FROM workspace_repositories ORDER BY rowid")?
        .query_map([], |row| row.get::<_, String>(0))?
        .map(|text| Ok(serde_json::from_str(&text?)?))
        .collect::<Result<Vec<Repository>>>()?;
    // The home repository leads, then the others in the order they were registered.
    found.sort_by_key(|record| record.slug != generated::home());
    Ok(found)
}

pub fn shown(db: &Connection) -> Result<Vec<Shown>> {
    Ok(all(db)?
        .into_iter()
        .map(|record| Shown {
            checkout: checkout(&record.slug).is_some(),
            areas: areas(&record.slug),
            record,
        })
        .collect())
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
pub fn register(
    db: &Connection,
    request: &Request,
    slug: &str,
    remote: &Option<String>,
    reason: &str,
    at: &str,
) -> Result<Value> {
    if !generated::slug(
        crate::workspace::provider::generated::provider_kind(slug),
        slug,
    ) || slug.len() > 32
    {
        return Err("A repository's slug is 1 to 32 lowercase letters, digits and single hyphens that begin with a letter, and is not other, design or api".into());
    }
    super::operations::nonblank(reason, "Repository reason")?;
    if let Some(remote) = remote {
        super::operations::nonblank(remote, "Repository remote")?;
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
