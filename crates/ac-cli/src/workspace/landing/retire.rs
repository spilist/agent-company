//! Close integration pull requests whose source commit already reached main, and say why the
//! others stay open. Each sweep judges every open pull request again, so nothing is recovered.
use super::{
    Result,
    generated::{self, Retirement},
    github::GitHub,
    github_publish,
    manual::{PENDING, REPO},
    oid, serial,
};
use crate::{slots::line, storage};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

const PREFIX: &str = "ac-report-";
const RECORD: &str = "landing-retired.json";
/// Closures in one sweep, which runs under the store lock.
const BATCH: usize = 10;
const RETRY_SECONDS: u64 = 600;

struct Checkout<'a> {
    repo: &'a Path,
    db: &'a Connection,
    main: &'a str,
    /// The head a merge hold names, when one exists.
    hold: Option<String>,
    /// Whether a missing head may be fetched by its branch. A reader never fetches.
    fetch: bool,
}

/// The fields the rule reads. A full page of pull requests would pass the transport's size limit.
const FIELDS: &str = r#"map({number, node_id, state, body: (if (.head.ref | startswith("ac-report-")) then .body else null end), head: {ref: .head.ref, sha: .head.sha, repo: {full_name: .head.repo.full_name}}, base: {ref: .base.ref, repo: {full_name: .base.repo.full_name}}})"#;

/// Up to ten pages of fifty. A longer listing is judged as far as it was read.
fn open(gh: &GitHub) -> Result<(Vec<Value>, bool)> {
    let mut all = Vec::new();
    for page in 1..=10 {
        let path = format!(
            "repos/{}/pulls?state=open&base=main&per_page=50&page={page}",
            gh.repository
        );
        let rows = gh.list(&[
            "api",
            "--hostname",
            "github.com",
            "--method",
            "GET",
            &path,
            "--jq",
            FIELDS,
        ])?;
        let full = rows.len() >= 50;
        all.extend(rows);
        if !full {
            return Ok((all, true));
        }
    }
    Ok((all, false))
}

/// Exit 1 says the commit is not an ancestor. Any other failure says nothing.
fn ancestor(repo: &Path, commit: &str, main: &str) -> Option<bool> {
    let status = Command::new("git")
        .current_dir(repo)
        .args(["merge-base", "--is-ancestor", commit, main])
        .stderr(Stdio::null())
        .status()
        .ok()?;
    match status.code() {
        Some(0) => Some(true),
        Some(1) => Some(false),
        _ => None,
    }
}

/// The report whose publication on this base carries this branch name.
fn owner(
    db: &Connection,
    branch: &str,
    base: &str,
    source: &str,
) -> Result<Option<(Value, String)>> {
    let mut reports = db.prepare(
        "SELECT t.document, json_extract(r.value,'$.id') FROM tasks t, json_each(t.document,'$.reports') r
         WHERE json_extract(r.value,'$.commit')=?1",
    )?;
    let rows = reports.query_map([source], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
    })?;
    for row in rows {
        let (task, Some(report)) = row? else { continue };
        let identity = storage::digest(format!("{report}:{base}").as_bytes());
        if github_publish::branch(&identity).is_ok_and(|name| name == branch) {
            return Ok(Some((serde_json::from_str(&task)?, report)));
        }
    }
    Ok(None)
}

/// The queue owns a report until its installation is recorded. A report it never finished is
/// held whatever its ancestry, because the queue never reopens a closed integration.
fn held(at: &Checkout, task: &Value, report: &str, current: bool, head: &str) -> Result<bool> {
    if at.hold.as_deref() == Some(head) {
        return Ok(true);
    }
    if at.db.table_exists(None, "landing_install_fence")?
        && at.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM landing_install_fence WHERE report=?1)",
            [report],
            |row| row.get(0),
        )?
    {
        return Ok(true);
    }
    if !current {
        return Ok(false);
    }
    if !at.db.table_exists(None, "landing_progress")? {
        return Ok(true);
    }
    let status: Option<String> = at
        .db
        .query_row(
            "SELECT status FROM landing_progress WHERE task=?1 AND report=?2",
            [task["id"].as_str().unwrap_or_default(), report],
            |row| row.get(0),
        )
        .optional()?;
    Ok(status.as_deref() != Some("done"))
}

/// One open pull request as the queue reads it, or None when it is not an integration here.
fn judge(at: &Checkout, repository: &str, pr: &Value) -> Result<Option<(Retirement, Value)>> {
    let Some(branch) = pr["head"]["ref"].as_str().filter(|name| {
        name.strip_prefix(PREFIX)
            .is_some_and(|rest| rest.len() == 32 && rest.bytes().all(|b| b.is_ascii_hexdigit()))
    }) else {
        return Ok(None);
    };
    if pr["state"] != "open" || !github_publish::pull_target(pr, repository, branch) {
        return Ok(None);
    }
    let head = pr["head"]["sha"]
        .as_str()
        .ok_or("Pull request head missing")?;
    let mut row = json!({"pr":pr["number"],"branch":branch,"head":head});
    let unknown = |mut row: Value, reason: &str| {
        row["disposition"] = json!("unknown");
        row["reason"] = json!(reason);
        Ok(Some((Retirement::Unknown, row)))
    };
    let commit = format!("{head}^{{commit}}");
    if line(at.repo, &["cat-file", "-e", &commit]).is_err()
        && (!at.fetch || serial::fetch_ref(at.repo, &format!("refs/heads/{branch}")).is_err())
    {
        return unknown(row, "its head is not in the checkout");
    }
    let Ok(parents) = line(at.repo, &["show", "-s", "--format=%P", head]) else {
        return unknown(row, "its head cannot be read");
    };
    let &[base, source] = parents.split(' ').collect::<Vec<_>>().as_slice() else {
        return unknown(row, "its head is not a two-parent integration");
    };
    row["base"] = json!(base);
    row["source"] = json!(source);
    let Some((task, report)) = owner(at.db, branch, base, source)? else {
        return unknown(row, "no report of this workspace published it");
    };
    let phase = task["state"]["phase"].as_str().unwrap_or("unknown");
    row["task"] = task["id"].clone();
    row["report"] = json!(report);
    row["phase"] = json!(phase);
    if !serial::integrate(at.repo, base, source)
        .is_ok_and(|built| built.is_some_and(|b| b.0 == head))
    {
        return unknown(
            row,
            "its head differs from the queue's integration of its parents",
        );
    }
    let on_main = ancestor(at.repo, source, at.main);
    let current = phase == "reported"
        && task["latest_report"] == report
        && task["reports"].as_array().is_some_and(|reports| {
            reports
                .iter()
                .any(|r| r["id"] == report && r["outcome"] == "delivered")
        });
    let finished = matches!(phase, "accepted" | "cancelled");
    let held = held(at, &task, &report, current, head)?;
    let decided = generated::retirement(true, on_main, held, current, finished);
    let id = task["id"].as_str().unwrap_or("unknown");
    let (name, reason) = match decided {
        Retirement::Close => ("close", format!("source {source} is on main")),
        Retirement::Queued => ("queued", format!("the queue still works on task {id}")),
        Retirement::Kept => (
            "kept",
            format!("source {source} is not on main and task {id} is {phase}"),
        ),
        Retirement::Left => (
            "left",
            format!(
                "source {source} is not on main and task {id} is {phase}. Close it if the work is abandoned"
            ),
        ),
        Retirement::Unknown => (
            "unknown",
            format!("Git could not tell whether source {source} is on main"),
        ),
    };
    row["disposition"] = json!(name);
    row["reason"] = json!(reason);
    Ok(Some((decided, row)))
}

type Judged = (Value, Retirement, Value);

/// Every open integration pull request in pull request order.
fn survey(at: &Checkout, gh: &GitHub) -> Result<(Vec<Judged>, bool)> {
    let (mut pulls, complete) = open(gh)?;
    pulls.sort_by_key(|pr| pr["number"].as_u64());
    let mut rows = Vec::new();
    for pr in pulls {
        if let Some((decided, row)) = judge(at, gh.repository, &pr)? {
            rows.push((pr, decided, row));
        }
    }
    Ok((rows, complete))
}

/// One request closes the pull request and explains it, so a lost reply loses neither.
fn close(gh: &GitHub, pr: &Value, row: &Value, main: &str) -> Result<()> {
    let number = pr["number"].as_u64().ok_or("Pull request number missing")?;
    let body = format!(
        "{}\n\n---\nClosed by the ac queue. Source commit {} of this integration on base {} is already on main at {main}. The branch is kept.",
        pr["body"].as_str().unwrap_or_default().trim_end(),
        row["source"].as_str().unwrap_or_default(),
        row["base"].as_str().unwrap_or_default(),
    );
    let closed = gh.request(
        "PATCH",
        &format!("repos/{}/pulls/{number}", gh.repository),
        Some(json!({"state":"closed","body":body})),
    )?;
    if closed["number"] != number || closed["state"] != "closed" {
        return Err("GitHub did not confirm the closure".into());
    }
    Ok(())
}

fn main_ref(repo: &Path) -> Result<String> {
    let main = line(repo, &["rev-parse", "--verify", "refs/remotes/origin/main"])?;
    if !oid(&main) {
        return Err("Fetched main is not a commit".into());
    }
    Ok(main)
}

fn hold_head(repo: &Path) -> Option<String> {
    let hold: Value = serde_json::from_slice(&fs::read(repo.join(PENDING)).ok()?).ok()?;
    hold["head"].as_str().map(str::to_owned)
}

/// Close what the rule closes, at most one batch, and return the lines for what stays open
/// with when to look again.
fn retire(
    root: &Path,
    repo: &Path,
    gh: &GitHub,
    main: &str,
    now: u64,
) -> Result<(Vec<String>, Option<u64>)> {
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let at = Checkout {
        repo,
        db: &db,
        main,
        hold: hold_head(repo),
        fetch: true,
    };
    let (rows, complete) = survey(&at, gh)?;
    let mut lines = Vec::new();
    let (mut failed, mut more) = (!complete, false);
    if !complete {
        lines.push("Integration PR listing is longer than 500. The rest was not read.".into());
    }
    let mut closed = 0;
    for (pr, decided, row) in rows {
        let number = &row["pr"];
        match decided {
            Retirement::Queued => (),
            Retirement::Close if closed == BATCH => more = true,
            Retirement::Close => {
                closed += 1;
                if let Err(error) = close(gh, &pr, &row, main) {
                    lines.push(format!("Integration PR #{number} not closed. {error}"));
                    failed = true;
                }
            }
            _ => lines.push(format!(
                "Integration PR #{number} stays open. {}",
                row["reason"].as_str().unwrap_or_default()
            )),
        }
    }
    // A failure waits. Otherwise the rest of a large backlog continues on the next pass.
    let retry = match (failed, more) {
        (true, _) => Some(now + RETRY_SECONDS),
        (false, true) => Some(now),
        (false, false) => None,
    };
    Ok((lines, retry))
}

/// One pass. The record keeps the lines of the last sweep so the logged holds stay the same
/// between sweeps.
fn pass(
    root: &Path,
    repo: &Path,
    gh: &GitHub,
    queue: &[(String, String)],
    now: u64,
) -> Result<Vec<String>> {
    let main = main_ref(repo)?;
    let key = storage::digest(json!([main, queue]).to_string().as_bytes());
    let path = root.join(RECORD);
    let record: Value = fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let changed =
        record["key"] != key.as_str() || record["retry"].as_u64().is_some_and(|at| at <= now);
    let pending = repo.join(PENDING);
    let red = pending.with_extension("red").try_exists()?;
    let installing = root.join("landing-install.json").try_exists()?;
    if !generated::retirement_due(changed, pending.try_exists()?, installing, red) {
        let mut lines: Vec<String> =
            serde_json::from_value(record["lines"].clone()).unwrap_or_default();
        if changed && red {
            lines.push("Integration PR sweep waits until the red main hold is cleared.".into());
        }
        return Ok(lines);
    }
    let (lines, retry) = retire(root, repo, gh, &main, now).unwrap_or_else(|error| {
        (
            vec![format!("Integration PR sweep failed. {error}")],
            Some(now + RETRY_SECONDS),
        )
    });
    let staged = path.with_extension("new");
    fs::write(
        &staged,
        json!({"key":key,"retry":retry,"lines":lines}).to_string(),
    )?;
    fs::rename(staged, path)?;
    Ok(lines)
}

/// Called by the supervisor under the store lock after its reports were stepped.
pub(super) fn sweep(root: &Path, queue: &[(String, String)]) -> Vec<String> {
    let gh = GitHub {
        repository: REPO,
        executable: Path::new("gh"),
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    serial::checkout()
        .and_then(|repo| pass(root, &repo, &gh, queue, now))
        .unwrap_or_else(|error| vec![format!("Integration PR sweep held. {error}")])
}

/// `ac worker integrations STORE`: the same judgement for every open integration, read only.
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
    };
    let (rows, complete) = survey(&at, &gh)?;
    let rows: Vec<Value> = rows.into_iter().map(|(_, _, row)| row).collect();
    Ok(json!({"main":main,"complete":complete,"integrations":rows}))
}

/// The standing-condition form: None when the queue owns every open integration, otherwise one
/// line of at most 300 characters naming the first three others and why they are open.
pub fn summary(view: &Value) -> Option<String> {
    let rows: Vec<&Value> = view["integrations"]
        .as_array()?
        .iter()
        .filter(|row| row["disposition"] != "queued")
        .collect();
    if rows.is_empty() && view["complete"] == true {
        return None;
    }
    let text = |value: &Value| value.as_str().unwrap_or("unknown").to_owned();
    let mut named: Vec<String> = rows
        .iter()
        .take(3)
        .map(|row| match text(&row["disposition"]).as_str() {
            "close" => format!("#{} source on main, the queue closes it", row["pr"]),
            "unknown" => format!("#{} {}", row["pr"], text(&row["reason"])),
            _ => format!(
                "#{} source not on main, task {} {}",
                row["pr"],
                text(&row["task"]),
                text(&row["phase"])
            ),
        })
        .collect();
    if rows.len() > 3 {
        named.push(format!("{} more", rows.len() - 3));
    }
    if view["complete"] != true {
        named.push("listing incomplete".into());
    }
    let line = format!("Open integrations beside the queue: {}", named.join("; "));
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

#[cfg(test)]
#[path = "retire_tests.rs"]
mod tests;
