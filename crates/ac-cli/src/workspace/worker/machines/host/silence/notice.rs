use super::{Main, Result, reclaim, state};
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
    branches: &[String],
) -> String {
    let unverified = |why: String| format!("Checkpoint unverified: {why}.");
    let slug = match reclaim::repository(view, &json!(task)) {
        Ok(slug) => slug,
        Err(error) => return unverified(error.to_string()),
    };
    let Some(path) = checkout(&slug) else {
        return unverified(format!("this controller has no checkout of {slug}"));
    };
    let mut command = Command::new("git");
    command
        .current_dir(&path)
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(["ls-remote", "origin"])
        .args(branches.iter().map(|name| format!("refs/heads/{name}")));
    let names = branches.join(" or ");
    match crate::workspace::landing::bounded_for(command, &[], Duration::from_secs(30)) {
        Ok(out) => {
            let out = String::from_utf8_lossy(&out);
            let found = branches.iter().find_map(|name| {
                let wanted = format!("refs/heads/{name}");
                out.lines().find_map(|line| {
                    let (commit, reference) = line.split_once('\t')?;
                    (reference == wanted).then(|| (name, commit.to_owned()))
                })
            });
            match found {
                Some((name, commit)) => {
                    format!("Continue from origin {name} at {commit} (`git fetch origin {name}`).")
                }
                None => format!(
                    "No pushed checkpoint: origin has no {names}, so work after the last report stays on the silent machine."
                ),
            }
        }
        Err(error) => unverified(format!("origin could not be read: {error}")),
    }
}
