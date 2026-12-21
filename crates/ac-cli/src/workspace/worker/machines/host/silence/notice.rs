use super::{Main, Result, reclaim, state};
use crate::workspace::{landing, report_commit::handoff_branch};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::{path::Path, process::Command, time::Duration};

fn db(root: &Path) -> Result<Connection> {
    let db = state(root, Duration::from_secs(5))?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS silence_held_notices(task TEXT PRIMARY KEY,
         revision TEXT NOT NULL, body TEXT NOT NULL) STRICT;",
    )?;
    Ok(db)
}

pub(super) fn hold(root: &Path, revision: &Value, body: &str) -> Result<()> {
    let task = revision["command"]["task"]
        .as_str()
        .ok_or("Revision has no task")?;
    let key = revision["key"].as_str().ok_or("Revision has no key")?;
    db(root)?.execute(
        "INSERT INTO silence_held_notices(task,revision,body) VALUES(?1,?2,?3)
         ON CONFLICT(task) DO UPDATE SET revision=excluded.revision, body=excluded.body",
        params![task, key, body],
    )?;
    Ok(())
}

pub(super) fn pending(root: &Path) -> Result<bool> {
    let db = db(root)?;
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM silence_held_notices)",
        [],
        |r| r.get(0),
    )?)
}

pub(super) fn post(main: &Main, task: &str) -> Result<()> {
    let db = db(main.root)?;
    let body: Option<String> = db
        .query_row(
            "SELECT body FROM silence_held_notices WHERE task=?1",
            [task],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(body) = body {
        main.say(task, body)?;
        db.execute("DELETE FROM silence_held_notices WHERE task=?1", [task])?;
    }
    Ok(())
}

pub(super) fn settle(main: &Main, journal: &Connection) -> Result<()> {
    let db = db(main.root)?;
    let rows = db
        .prepare("SELECT task,revision,body FROM silence_held_notices")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<Vec<(String, String, String)>>>()?;
    for (task, revision, body) in rows {
        let accepted: bool = journal.query_row(
            "SELECT EXISTS(SELECT 1 FROM workspace_requests WHERE key=?1)",
            [&revision],
            |r| r.get(0),
        )?;
        if accepted {
            main.say(&task, body)?;
        }
        db.execute(
            "DELETE FROM silence_held_notices WHERE task=?1 AND revision=?2",
            params![task, revision],
        )?;
    }
    Ok(())
}

pub(super) fn checkpoint(
    checkout: fn(&str) -> Option<std::path::PathBuf>,
    view: &Value,
    task: &str,
    session: &str,
) -> String {
    let unverified = |why: String| format!("Checkpoint unverified: {why}.");
    let slug = match reclaim::repository(view, &json!(task)) {
        Ok(slug) => slug,
        Err(error) => return unverified(error.to_string()),
    };
    let Some(path) = checkout(&slug) else {
        return unverified(format!("this controller has no checkout of {slug}"));
    };
    let name = handoff_branch(session, task);
    let wanted = format!("refs/heads/{name}");
    let mut command = Command::new("git");
    command
        .current_dir(path)
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(["ls-remote", "origin", &wanted]);
    let output = landing::bounded_for(command, &[], Duration::from_secs(30));
    if let Ok(bytes) = &output
        && let Some(commit) = exact_tip(bytes, &wanted)
    {
        return format!("Continue from origin {name} at {commit} (`git fetch origin {name}`).");
    }
    let reason = if matches!(output.as_deref(), Ok([])) {
        format!("origin has no {name}")
    } else {
        "origin could not be read".to_owned()
    };
    unverified(format!(
        "{reason}. Check locally on the controller with `git ls-remote origin {wanted}`"
    ))
}

pub(super) fn exact_tip<'a>(bytes: &'a [u8], wanted: &str) -> Option<&'a str> {
    let line = std::str::from_utf8(bytes).ok()?.strip_suffix('\n')?;
    let (commit, reference) = line.split_once('\t')?;
    (reference == wanted && landing::oid(commit)).then_some(commit)
}
