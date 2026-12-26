use super::{Draft, Result, github, payload};
use crate::storage::create_directory;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::{Value, json};
use std::{path::Path, time::Duration};

fn connect(store: &Path) -> Result<Connection> {
    create_directory(store)?;
    let db = Connection::open(store.join("issues.sqlite3"))?;
    db.busy_timeout(Duration::from_secs(5))?;
    db.execute_batch("PRAGMA synchronous=FULL;")?;
    let version: u32 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
    match version {
        0 => db.execute_batch("BEGIN IMMEDIATE; CREATE TABLE IF NOT EXISTS writes (repository TEXT NOT NULL, key TEXT NOT NULL, request TEXT NOT NULL, receipt TEXT, PRIMARY KEY(repository,key)) STRICT; PRAGMA user_version=1; COMMIT;")?,
        1 => (),
        _ => return Err(format!("unsupported issue schema version {version}").into()),
    }
    Ok(db)
}

pub fn submit(store: &Path, repo: &str, number: Option<&str>, draft: &Draft) -> Result<Value> {
    let normalized_repo = repo.to_ascii_lowercase();
    let repo = normalized_repo.as_str();
    let path = github::endpoint(repo, number)?;
    let body = payload(draft);
    let request = json!({"method":if number.is_some(){"PATCH"}else{"POST"},"path":path,"body":body,"expected":draft.expected});
    let encoded = serde_json::to_string(&request)?;
    let mut db = connect(store)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let existing: Option<(String, Option<String>)> = tx
        .query_row(
            "SELECT request,receipt FROM writes WHERE repository=?1 AND key=?2",
            params![repo, draft.key],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    if let Some((previous, receipt)) = existing {
        if previous != encoded {
            return Err("write key already identifies different content; preserve the old request and use a new key for a new change".into());
        }
        return match receipt {
            Some(receipt) => Ok(serde_json::from_str(&receipt)?),
            None => Err(format!("write {} has an unknown outcome; inspect GitHub and use ac issues reconcile with its exact issue number before another attempt",draft.key).into()),
        };
    }
    if let Some(number) = number {
        let pending: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM writes WHERE repository=?1 AND receipt IS NULL AND json_extract(request,'$.path')=?2)", params![repo,path], |row| row.get(0))?;
        if pending {
            return Err(
                "another unresolved write targets this issue; reconcile it before updating".into(),
            );
        }
        let expected = draft
            .expected
            .as_deref()
            .ok_or("update requires expected from ac issues inspect")?;
        if github::fingerprint(&github::read(repo, number)?)? != expected {
            return Err(
                "issue changed since inspection; inspect it again and review the intended change"
                    .into(),
            );
        }
    }
    tx.execute(
        "INSERT INTO writes(repository,key,request) VALUES (?1,?2,?3)",
        params![repo, draft.key, encoded],
    )?;
    tx.commit()?;
    let sent = github::invoke(request["method"].as_str().unwrap(), &path, Some(&body));
    let issue = sent.map_err(|error| {
        format!(
            "write {} may have reached GitHub; do not resend it blindly: {error}",
            draft.key
        )
    })?;
    complete(&db, repo, &draft.key, &request, &issue)
}

fn complete(
    db: &Connection,
    repo: &str,
    key: &str,
    request: &Value,
    issue: &Value,
) -> Result<Value> {
    if github::normalize(issue)? != request["body"] || issue.get("pull_request").is_some() {
        return Err(
            "GitHub result differs from the requested issue; outcome remains unresolved".into(),
        );
    }
    let number = issue["number"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or("GitHub returned no issue number")?;
    if request["method"] == "PATCH"
        && request["path"] != github::endpoint(repo, Some(&number.to_string()))?
    {
        return Err("reconciliation target differs from the intended issue".into());
    }
    let url = issue["html_url"]
        .as_str()
        .ok_or("GitHub returned no issue URL")?;
    if !url.eq_ignore_ascii_case(&format!("https://github.com/{repo}/issues/{number}")) {
        return Err("GitHub result belongs to a different repository".into());
    }
    let receipt =
        json!({"key":key,"url":url,"number":number,"fingerprint":github::fingerprint(issue)?});
    let encoded = serde_json::to_string(&receipt)?;
    let changed = db.execute(
        "UPDATE writes SET receipt=?3 WHERE repository=?1 AND key=?2 AND receipt IS NULL",
        params![repo, key, encoded],
    )?;
    if changed == 0 {
        let existing: String = db.query_row(
            "SELECT receipt FROM writes WHERE repository=?1 AND key=?2",
            params![repo, key],
            |row| row.get(0),
        )?;
        if existing != encoded {
            return Err("write already has a different receipt; inspect possible duplicate issues before proceeding".into());
        }
    }
    Ok(receipt)
}

pub fn reconcile(store: &Path, repo: &str, key: &str, number: &str) -> Result<Value> {
    let normalized_repo = repo.to_ascii_lowercase();
    let repo = normalized_repo.as_str();
    let db = connect(store)?;
    let request: String = db.query_row(
        "SELECT request FROM writes WHERE repository=?1 AND key=?2",
        params![repo, key],
        |row| row.get(0),
    )?;
    let issue = github::read(repo, number)?;
    complete(&db, repo, key, &serde_json::from_str(&request)?, &issue)
}
