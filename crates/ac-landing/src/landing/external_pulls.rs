//! Read-only discovery of external pull requests. Delivery is deliberately separate.
use super::{
    Result,
    github::GitHub,
    github_publish::{REPO, ours},
};
use crate::storage;
use ac_agents::file_lock::FileLock;
use rusqlite::OptionalExtension;
use serde_json::{Value, json};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const SNAPSHOT: &str = "external-pulls.json";
const MAX_BYTES: u64 = 1_000_000;

const PAGE: usize = 50;
const PAGES: usize = 10;
const FIELDS: &str = "map({number, state, title, author_association, user: {login: .user.login}, base: {repo: {full_name: .base.repo.full_name}}})";

// Never return a prefix of the list as a successful observation.
fn pages(mut get: impl FnMut(usize) -> Result<Vec<Value>>) -> Result<Vec<Value>> {
    let mut all = Vec::new();
    for page in 1..=PAGES {
        let rows = get(page)?;
        if rows.len() > PAGE {
            return Err("GitHub returned an oversized page".into());
        }
        let full = rows.len() == PAGE;
        all.extend(rows);
        if !full {
            return Ok(all);
        }
    }
    Err("GitHub pull request listing was incomplete".into())
}

fn discover(gh: &GitHub) -> Result<Vec<Value>> {
    pages(|page| {
        let path = format!("repos/{REPO}/pulls?state=open&per_page={PAGE}&page={page}");
        gh.list(&[
            "api",
            "--hostname",
            "github.com",
            "--method",
            "GET",
            &path,
            "--jq",
            FIELDS,
        ])
    })
}

fn external(rows: Vec<Value>) -> Result<Vec<Value>> {
    let mut found = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for row in rows {
        if row["state"] != "open" || row["base"]["repo"]["full_name"] != REPO {
            return Err("Unexpected GitHub pull request state or repository".into());
        }
        let association = row["author_association"]
            .as_str()
            .ok_or("Missing author association")?;
        match association {
            "OWNER" | "MEMBER" => continue,
            "COLLABORATOR" | "CONTRIBUTOR" | "FIRST_TIMER" | "FIRST_TIME_CONTRIBUTOR" | "NONE" => {
                ()
            }
            _ => return Err("Unknown GitHub author association".into()),
        }
        let number = row["number"]
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or("Invalid PR number")?;
        if !seen.insert(number) {
            return Err("Duplicate PR number in listing".into());
        }
        let author = row["user"]["login"]
            .as_str()
            .filter(|s| {
                !s.is_empty()
                    && s.len() <= 39
                    && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
            .ok_or("Invalid PR author")?;
        let title = row["title"]
            .as_str()
            .filter(|s| !s.is_empty() && s.chars().count() <= 256)
            .ok_or("Invalid PR title")?;
        let key = format!("external-pull-spilist-agent-company-{number}");
        found.push(json!({"key":key,"number":number,"author":author,"title":title,"url":format!("https://github.com/{REPO}/pull/{number}")}));
    }
    Ok(found)
}

/// Candidate data only. Calling this does not notify anyone or mutate the journal.
pub fn list() -> Result<Value> {
    Ok(json!({"repository": REPO, "pulls": external(discover(&ours())?)}))
}

/// Read only local, fully validated data; a failed poll never replaces its prior list.
pub fn snapshot(store: &Path) -> Result<Option<Value>> {
    let path = store.join(SNAPSHOT);
    let metadata = match fs::metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    if !metadata.is_file() || metadata.len() > MAX_BYTES {
        return Err("Invalid external pull snapshot".into());
    }
    let mut saved: Value = serde_json::from_slice(&fs::read(path)?)?;
    let pulls = saved["pulls"].as_array().ok_or("Missing external pulls")?;
    if saved["repository"] != REPO
        || pulls.len() > PAGE * PAGES
        || !matches!(saved["state"].as_str(), Some("ok" | "unknown"))
    {
        return Err("Invalid external pull snapshot".into());
    }
    let mut seen = std::collections::HashSet::new();
    for pull in pulls {
        let number = pull["number"]
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or("Invalid pull number")?;
        if !seen.insert(number) {
            return Err("Duplicate PR in snapshot".into());
        }
        if pull["key"] != format!("external-pull-spilist-agent-company-{number}")
            || pull["url"] != format!("https://github.com/{REPO}/pull/{number}")
            || !pull["author"].as_str().is_some_and(|s| {
                !s.is_empty()
                    && s.len() <= 39
                    && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
            || !pull["title"]
                .as_str()
                .is_some_and(|s| !s.is_empty() && s.chars().count() <= 256)
        {
            return Err("Invalid external pull snapshot entry".into());
        }
    }
    let at = saved["observed_at"]
        .as_u64()
        .ok_or("Missing external pull observation time")?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let valid = saved["valid_seconds"]
        .as_u64()
        .filter(|n| (1..=86400).contains(n))
        .ok_or("Missing external pull validity")?;
    if at > now || now.saturating_sub(at) > valid {
        saved["state"] = json!("unknown");
    }
    Ok(Some(saved))
}

fn save(store: &Path, valid_seconds: u64, result: Result<Value>) -> Result<Value> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let (next, error) = match result {
        Ok(mut value) => {
            value["state"] = json!("ok");
            value["observed_at"] = json!(now);
            value["valid_seconds"] = json!(valid_seconds);
            (value, None)
        }
        Err(error) => {
            let mut value = snapshot(store)?
                .unwrap_or_else(|| json!({"repository": REPO, "pulls": [], "observed_at": now, "valid_seconds": valid_seconds}));
            value["state"] = json!("unknown");
            (value, Some(error))
        }
    };
    let temp = store.join(format!(".{SNAPSHOT}.{}.tmp", std::process::id()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temp)?;
    let written = (|| -> Result<()> {
        file.write_all(&serde_json::to_vec(&next)?)?;
        file.sync_all()?;
        fs::rename(&temp, store.join(SNAPSHOT))?;
        Ok(())
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written?;
    if let Some(error) = error {
        return Err(error);
    }
    Ok(next)
}

/// Explicit scheduled refresh, never called by a board read.
pub fn refresh(store: &Path, valid_seconds: u64, reporter: &str) -> Result<Value> {
    if !(1..=86400).contains(&valid_seconds) {
        return Err("Invalid external pull validity".into());
    }
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(store.join("external-pulls.lock"))?;
    let _lock = FileLock::attempt(lock).map_err(|_| "External pull refresh is already running")?;
    let mut saved = save(store, valid_seconds, list())?;
    let db = storage::read_database(&store.join("journal.sqlite3"))?;
    let pending = undelivered(
        &db,
        saved["pulls"].as_array().ok_or("Missing external pulls")?,
        reporter,
    )?;
    saved["reporter"] = json!(reporter);
    saved["pending"] = json!(pending);
    Ok(saved)
}

fn undelivered(db: &rusqlite::Connection, pulls: &[Value], reporter: &str) -> Result<Vec<Value>> {
    let mut pending = Vec::new();
    for pull in pulls {
        let key = pull["key"].as_str().ok_or("Missing external pull key")?;
        let receipt: Option<(String, String, bool)> = db.query_row(
            "SELECT json_extract(request,'$.actor'),json_extract(request,'$.command.operation'),EXISTS(SELECT 1 FROM workspace_comments WHERE id=?1 AND actor=?2) FROM workspace_requests WHERE key=?1",
            [key, reporter], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).optional()?;
        match receipt {
            None => pending.push(pull.clone()),
            Some((actor, operation, true)) if actor == reporter && operation == "comment" => (),
            Some(_) => return Err("External pull request key is occupied".into()),
        }
    }
    Ok(pending)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(number: u64, association: &str) -> Value {
        json!({"number":number,"state":"open","base":{"repo":{"full_name":REPO}},"user":{"login":"fixture-user"},"title":"Synthetic contribution","author_association":association})
    }
    #[test]
    fn pages_and_partial_failure() {
        let all = pages(|page| match page {
            1 => Ok((1..=50).map(|n| row(n, "CONTRIBUTOR")).collect()),
            2 => Ok(vec![row(51, "NONE")]),
            _ => unreachable!(),
        })
        .unwrap();
        assert_eq!(all.len(), 51);
        assert!(
            pages(|page| if page == 1 {
                Ok(all[..50].to_vec())
            } else {
                Err("fixture outage".into())
            })
            .is_err()
        );
        assert!(pages(|_| Ok(all[..50].to_vec())).is_err());
    }
    #[test]
    fn external_numbers_are_stable_and_internal_authors_are_excluded() {
        let all = external(vec![row(1446, "FIRST_TIME_CONTRIBUTOR"), row(2, "OWNER")]).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0]["key"], "external-pull-spilist-agent-company-1446");
        assert_eq!(
            all[0]["url"],
            "https://github.com/spilist/agent-company/pull/1446"
        );
        assert!(external(vec![row(5, "UNKNOWN")]).is_err());
    }
    #[test]
    fn snapshot_survives_failure_and_expires() {
        let dir = tempfile::tempdir().unwrap();
        let pulls = external(vec![row(1446, "CONTRIBUTOR")]).unwrap();
        save(
            dir.path(),
            600,
            Ok(json!({"repository":REPO,"pulls":pulls})),
        )
        .unwrap();
        let original = snapshot(dir.path()).unwrap().unwrap();
        assert_eq!(original["state"], "ok");
        assert!(save(dir.path(), 600, Err("offline".into())).is_err());
        let failed = snapshot(dir.path()).unwrap().unwrap();
        assert_eq!(failed["state"], "unknown");
        assert_eq!(failed["pulls"], original["pulls"]);
        let mut expired = original;
        expired["observed_at"] = json!(0);
        std::fs::write(dir.path().join(SNAPSHOT), expired.to_string()).unwrap();
        let expired = snapshot(dir.path()).unwrap().unwrap();
        assert_eq!(expired["state"], "unknown");
        assert_eq!(expired["pulls"][0]["number"], 1446);
    }
    #[test]
    fn receipt_requires_matching_author_and_actual_comment() {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE workspace_requests(key TEXT, request TEXT); CREATE TABLE workspace_comments(id TEXT, actor TEXT);").unwrap();
        let pulls = external(vec![row(1446, "CONTRIBUTOR"), row(1447, "CONTRIBUTOR")]).unwrap();
        assert_eq!(
            undelivered(&db, &pulls, "fixture-reporter").unwrap().len(),
            2
        );
        let key = pulls[0]["key"].as_str().unwrap();
        let request =
            json!({"actor":"fixture-reporter","command":{"operation":"comment"}}).to_string();
        db.execute(
            "INSERT INTO workspace_requests VALUES (?1,?2)",
            rusqlite::params![key, request],
        )
        .unwrap();
        assert!(undelivered(&db, &pulls, "fixture-reporter").is_err());
        db.execute(
            "INSERT INTO workspace_comments VALUES (?1,?2)",
            rusqlite::params![key, "fixture-reporter"],
        )
        .unwrap();
        assert_eq!(
            undelivered(&db, &pulls, "fixture-reporter").unwrap()[0]["number"],
            1447
        );
        assert!(undelivered(&db, &pulls, "another-reporter").is_err());
    }
}
