//! A ready notice is held from just before its revision is sent until it is posted.
//! A pass interrupted in between posts it later when the server confirms that return, or drops it when the return never happened.
use super::{Main, Result, reclaim, state};
use crate::workspace::{client, repositories};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::{path::Path, process::Command, time::Duration};

fn db(root: &Path) -> Result<Connection> {
    let db = state(root, Duration::from_secs(5))?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS silence_notices(task TEXT PRIMARY KEY, holder TEXT NOT NULL,
         sortie TEXT NOT NULL, request TEXT NOT NULL, body TEXT NOT NULL) STRICT;",
    )?;
    Ok(db)
}

/// Holds BODY for TASK before REQUEST, the keyed revision, returns HOLDER's SORTIE to ready.
pub(super) fn hold(
    root: &Path,
    holder: &str,
    sortie: &str,
    request: &Value,
    body: &str,
) -> Result<()> {
    let task = request["command"]["task"]
        .as_str()
        .ok_or("Revision has no task")?;
    db(root)?.execute(
        "INSERT INTO silence_notices(task,holder,sortie,request,body) VALUES(?1,?2,?3,?4,?5)
         ON CONFLICT(task) DO UPDATE SET holder=excluded.holder, sortie=excluded.sortie,
         request=excluded.request, body=excluded.body",
        params![task, holder, sortie, request.to_string(), body],
    )?;
    Ok(())
}

pub(super) fn pending(root: &Path) -> Result<bool> {
    Ok(
        db(root)?.query_row("SELECT EXISTS(SELECT 1 FROM silence_notices)", [], |r| {
            r.get(0)
        })?,
    )
}

/// Posts TASK's held notice once its revision was accepted in this pass.
pub(super) fn post(main: &Main, task: &str) -> Result<()> {
    let db = db(main.root)?;
    let body: Option<String> = db
        .query_row(
            "SELECT body FROM silence_notices WHERE task=?1",
            [task],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(body) = body {
        main.say(task, body)?;
        db.execute("DELETE FROM silence_notices WHERE task=?1", [task])?;
    }
    Ok(())
}

/// Settles notices an interrupted pass left: while the holder still runs its sortie the revision
/// never applied and the notice goes; otherwise the identical keyed revision is sent again, and
/// its replayed receipt confirms the return before the notice is posted, while a refusal drops it.
pub(super) fn settle(main: &Main) -> Result<()> {
    let db = db(main.root)?;
    let rows = db
        .prepare("SELECT task,holder,sortie,request,body FROM silence_notices")?
        .query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?
        .collect::<rusqlite::Result<Vec<(String, String, String, String, String)>>>()?;
    if rows.is_empty() {
        return Ok(());
    }
    let view = client::json_call(main.endpoint, &main.key, "state", None)?;
    for (task, holder, sortie, request, body) in rows {
        let held = reclaim::named(&view["journal"]["tasks"], "id", &json!(task)).is_some_and(|t| {
            matches!(t["state"]["phase"].as_str(), Some("running" | "waiting"))
                && t["current_sortie"] == sortie.as_str()
                && reclaim::named(&t["sorties"], "id", &t["current_sortie"])
                    .is_some_and(|s| s["owner"] == holder.as_str())
        });
        if !held {
            let revision: Value = serde_json::from_str(&request)?;
            match client::json_call(main.endpoint, &main.key, "commands", Some(&revision)) {
                Ok(_) => main.say(&task, body)?,
                Err(error) if error.downcast_ref::<client::Refused>().is_none() => {
                    return Err(error);
                }
                Err(_) => {}
            }
        }
        db.execute(
            "DELETE FROM silence_notices WHERE task=?1 AND request=?2",
            params![task, request],
        )?;
    }
    Ok(())
}

/// BRANCHES are the handoff refs report accepts, in its order of preference.
pub(super) fn checkpoint(view: &Value, task: &str, branches: &[String]) -> String {
    let unverified = |why: String| format!("Checkpoint unverified: {why}.");
    let slug = match reclaim::repository(view, &json!(task)) {
        Ok(slug) => slug,
        Err(error) => return unverified(error.to_string()),
    };
    let Some(path) = repositories::checkout(&slug) else {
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
