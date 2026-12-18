//! The reader's side of retirement: the same judgement without closing anything.
use super::{Checkout, hold_head, main_ref, reports, survey};
use crate::{
    storage,
    workspace::landing::{Result, github::GitHub, github_publish, manual::REPO},
};
use serde_json::{Value, json};
use std::{
    env,
    path::{Path, PathBuf},
};

/// `ac worker integrations STORE`: the same judgement for every open integration. It closes
/// and fetches nothing; rebuilding an integration writes only unreferenced Git objects.
pub fn integrations(store: &Path) -> Result<Value> {
    let repo = match env::var_os("AC_LANDING_GITHUB_CHECKOUT") {
        Some(path) => PathBuf::from(path),
        None => env::current_dir()?,
    };
    github_publish::verify_remote(Path::new("git"), &repo, REPO)?;
    let gh = GitHub {
        repository: REPO,
        executable: Path::new("gh"),
    };
    let main = main_ref(&repo)?;
    let db = storage::read_database(&store.join("journal.sqlite3"))?;
    let at = Checkout {
        repo: &repo,
        db: &db,
        main: &main,
        hold: hold_head(&repo),
        fetch: false,
        reports: reports(&db)?,
    };
    let (rows, complete) = survey(&at, &gh)?;
    let rows: Vec<Value> = rows.into_iter().map(|(_, row)| row).collect();
    Ok(json!({"main":main,"complete":complete,"integrations":rows}))
}

/// The standing-condition form: None unless a pull request waits for main to close or to
/// identify it, otherwise one line of at most 300 characters naming the first three.
pub(super) fn summary(view: &Value) -> Option<String> {
    let rows: Vec<&Value> = view["integrations"]
        .as_array()?
        .iter()
        .filter(|row| row["disposition"] == "left" || row["disposition"] == "unknown")
        .collect();
    if rows.is_empty() && view["complete"] == true {
        return None;
    }
    let text = |value: &Value| value.as_str().unwrap_or("unknown").to_owned();
    let mut named: Vec<String> = rows
        .iter()
        .take(3)
        .map(|row| match row["disposition"].as_str() {
            Some("left") => format!(
                "#{} task {} {} without its commit on main, close if abandoned",
                row["pr"],
                text(&row["task"]),
                text(&row["phase"])
            ),
            _ => format!("#{} {}", row["pr"], text(&row["reason"])),
        })
        .collect();
    if rows.len() > 3 {
        named.push(format!("{} more", rows.len() - 3));
    }
    if view["complete"] != true {
        named.push("listing incomplete".into());
    }
    let line = format!("Integration PRs left for main: {}", named.join("; "));
    Some(line.chars().take(300).collect())
}

/// `ac worker integrations STORE --check`: exit 0 with nothing to say, 1 with the line.
pub fn check(store: &Path) -> Result<bool> {
    let Some(line) = summary(&integrations(store)?) else {
        return Ok(true);
    };
    println!("{line}");
    Ok(false)
}
