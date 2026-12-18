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
    collections::HashMap,
    fs,
    path::Path,
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

const PREFIX: &str = "ac-report-";
const RECORD: &str = "landing-retired.json";
const BATCH: usize = 10;
const RETRY_SECONDS: u64 = 600;

struct Checkout<'a> {
    repo: &'a Path,
    db: &'a Connection,
    main: &'a str,
    hold: Option<String>,
    fetch: bool,
    reports: Reports,
}

const FIELDS: &str = r#"map({number, node_id, state, head: {ref: .head.ref, sha: .head.sha, repo: {full_name: .head.repo.full_name}}, base: {ref: .base.ref, repo: {full_name: .base.repo.full_name}}})"#;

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

type Reports = HashMap<String, Vec<(String, String)>>;

fn reports(db: &Connection) -> Result<Reports> {
    let mut all = Reports::new();
    let mut rows = db.prepare(
        "SELECT json_extract(r.value,'$.commit'), t.id, json_extract(r.value,'$.id')
         FROM tasks t, json_each(t.document,'$.reports') r",
    )?;
    let found = rows.query_map([], |row| {
        Ok((
            row.get::<_, Option<String>>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<String>>(2)?,
        ))
    })?;
    for row in found {
        if let (Some(commit), task, Some(report)) = row? {
            all.entry(commit).or_default().push((task, report));
        }
    }
    Ok(all)
}

fn owner(at: &Checkout, branch: &str, base: &str, source: &str) -> Result<Option<(Value, String)>> {
    for (task, report) in at.reports.get(source).into_iter().flatten() {
        let identity = storage::digest(format!("{report}:{base}").as_bytes());
        if github_publish::branch(&identity).is_ok_and(|name| name == branch) {
            let document: String =
                at.db
                    .query_row("SELECT document FROM tasks WHERE id=?1", [task], |row| {
                        row.get(0)
                    })?;
            return Ok(Some((serde_json::from_str(&document)?, report.clone())));
        }
    }
    Ok(None)
}

fn held(at: &Checkout, task: &Value, report: &str, finished: bool, head: &str) -> Result<bool> {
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
    if finished || task["latest_report"] != report {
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

fn identify(
    at: &Checkout,
    branch: &str,
    head: &str,
    row: &mut Value,
) -> Result<std::result::Result<(Value, String, String), &'static str>> {
    let commit = format!("{head}^{{commit}}");
    if line(at.repo, &["cat-file", "-e", &commit]).is_err()
        && (!at.fetch || serial::fetch_ref(at.repo, &format!("refs/heads/{branch}")).is_err())
    {
        return Ok(Err("its head is not in the checkout"));
    }
    let Ok(parents) = line(at.repo, &["show", "-s", "--format=%P", head]) else {
        return Ok(Err("its head cannot be read"));
    };
    let &[base, source] = parents.split(' ').collect::<Vec<_>>().as_slice() else {
        return Ok(Err("its head is not a two-parent integration"));
    };
    row["base"] = json!(base);
    row["source"] = json!(source);
    let Some((task, report)) = owner(at, branch, base, source)? else {
        return Ok(Err("no report of this workspace published it"));
    };
    row["task"] = task["id"].clone();
    row["report"] = json!(report);
    row["phase"] = task["state"]["phase"].clone();
    Ok(match serial::integrate(at.repo, base, source) {
        Ok(Some(built)) if built.0 == head => Ok((task, report, source.to_owned())),
        Ok(_) => Err("its head differs from the queue's integration of its parents"),
        Err(_) => Err("the checkout could not rebuild its integration"),
    })
}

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
    let (decided, reason) = match identify(at, branch, head, &mut row)? {
        Err(why) => (
            generated::retirement(false, None, false, false, false),
            why.to_owned(),
        ),
        Ok((task, report, source)) => {
            let phase = task["state"]["phase"].as_str().unwrap_or("unknown");
            let id = task["id"].as_str().unwrap_or("unknown");
            let on_main = ancestor(at.repo, &source, at.main);
            let delivered = task["reports"].as_array().and_then(|reports| {
                reports
                    .iter()
                    .find(|r| r["id"] == report.as_str() && r["outcome"] == "delivered")
            });
            let current = phase == "reported"
                && task["latest_report"] == report.as_str()
                && delivered.is_some_and(|item| serial::eligible(at.db, item).unwrap_or(true));
            let finished = matches!(phase, "accepted" | "cancelled");
            let held = held(at, &task, &report, finished, head)?;
            let decided = generated::retirement(true, on_main, held, current, finished);
            row["on_main"] = json!(on_main);
            let reason = match decided {
                Retirement::Close => format!("source {source} is on main"),
                Retirement::Queued if on_main == Some(true) => {
                    format!("source {source} is on main but the queue has not finished task {id}")
                }
                Retirement::Queued => format!("the queue still works on task {id}"),
                Retirement::Kept => {
                    format!("source {source} is not on main and task {id} is {phase}")
                }
                Retirement::Left => format!(
                    "source {source} is not on main and task {id} is {phase}. Close it if the work was abandoned or landed as another commit"
                ),
                Retirement::Unknown => {
                    format!("Git could not tell whether source {source} is on main")
                }
            };
            (decided, reason)
        }
    };
    row["disposition"] = json!(match decided {
        Retirement::Close => "close",
        Retirement::Queued => "queued",
        Retirement::Kept => "kept",
        Retirement::Left => "left",
        Retirement::Unknown => "unknown",
    });
    row["reason"] = json!(reason);
    Ok(Some((decided, row)))
}

fn survey(at: &Checkout, gh: &GitHub) -> Result<(Vec<(Retirement, Value)>, bool)> {
    let (mut pulls, complete) = open(gh)?;
    pulls.sort_by_key(|pr| pr["number"].as_u64());
    let mut rows = Vec::new();
    for pr in pulls {
        match judge(at, gh.repository, &pr) {
            Ok(Some(row)) => rows.push(row),
            Ok(None) => (),
            Err(error) => rows.push((
                generated::retirement(false, None, false, false, false),
                json!({"pr":pr["number"],"disposition":"unknown",
                    "reason":format!("it could not be judged. {error}")}),
            )),
        }
    }
    Ok((rows, complete))
}

fn close(gh: &GitHub, row: &Value, main: &str) -> Result<()> {
    let number = row["pr"].as_u64().ok_or("Pull request number missing")?;
    let branch = row["branch"]
        .as_str()
        .ok_or("Pull request branch missing")?;
    let pr = gh.pull(number)?;
    if pr["state"] != "open"
        || pr["head"]["sha"] != row["head"]
        || !github_publish::pull_target(&pr, gh.repository, branch)
    {
        return Err("It changed after it was listed".into());
    }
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

#[derive(Default)]
struct Swept {
    lines: Vec<String>,
    retry: Option<u64>,
    watch: Vec<(String, String)>,
    cursor: Option<u64>,
}

fn retire(
    db: &Connection,
    repo: &Path,
    gh: &GitHub,
    main: &str,
    now: u64,
    limit: usize,
    cursor: Option<u64>,
) -> Result<Swept> {
    let at = Checkout {
        repo,
        db,
        main,
        hold: hold_head(repo),
        fetch: true,
        reports: reports(db)?,
    };
    let (rows, complete) = survey(&at, gh)?;
    let mut candidates: Vec<u64> = rows
        .iter()
        .filter_map(|(decision, row)| {
            (*decision == Retirement::Close)
                .then(|| row["pr"].as_u64())
                .flatten()
        })
        .collect();
    if let Some(cursor) = cursor {
        let start = candidates.iter().position(|pr| *pr > cursor).unwrap_or(0);
        candidates.rotate_left(start);
    }
    let more = candidates.len() > limit;
    candidates.truncate(limit);
    let mut swept = Swept {
        cursor: more.then(|| candidates.last().copied()).flatten(),
        ..Swept::default()
    };
    let mut failed = !complete;
    if !complete {
        let line = "Integration PR listing is longer than 500. The rest was not read.";
        swept.lines.push(line.into());
    }
    for (decided, row) in rows {
        let number = &row["pr"];
        match decided {
            Retirement::Queued if row["on_main"] != true => continue,
            Retirement::Close if !number.as_u64().is_some_and(|pr| candidates.contains(&pr)) => (),
            Retirement::Close => {
                if let Err(error) = close(gh, &row, main) {
                    let line = format!("Integration PR #{number} not closed. {error}");
                    swept.lines.push(line);
                    failed = true;
                }
            }
            _ => {
                swept.lines.push(format!(
                    "Integration PR #{number} stays open. {}",
                    row["reason"].as_str().unwrap_or_default()
                ));
                if let (Some(task), Some(phase)) = (row["task"].as_str(), row["phase"].as_str()) {
                    swept.watch.push((task.into(), phase.into()));
                }
            }
        }
    }
    swept.retry = match (failed, more) {
        (true, _) => Some(now + RETRY_SECONDS),
        (false, true) => Some(now),
        (false, false) => None,
    };
    Ok(swept)
}

fn moved(db: &Connection, record: &Value) -> bool {
    let watch: Vec<(String, String)> =
        serde_json::from_value(record["watch"].clone()).unwrap_or_default();
    watch.iter().any(|(task, phase)| {
        let now: rusqlite::Result<Option<String>> = db.query_row(
            "SELECT json_extract(document,'$.state.phase') FROM tasks WHERE id=?1",
            [task],
            |row| row.get(0),
        );
        !now.is_ok_and(|now| now.as_deref() == Some(phase.as_str()))
    })
}

fn pass(
    root: &Path,
    repo: &Path,
    gh: &GitHub,
    queue: &[(String, String)],
    now: u64,
    limit: usize,
) -> Result<Vec<String>> {
    let main = main_ref(repo)?;
    let key = storage::digest(json!([main, queue]).to_string().as_bytes());
    let path = root.join(RECORD);
    let record: Value = fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let changed = record["key"] != key.as_str()
        || record["retry"].as_u64().is_some_and(|at| at <= now)
        || moved(&db, &record);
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
    let swept = retire(&db, repo, gh, &main, now, limit, record["cursor"].as_u64()).unwrap_or_else(
        |error| Swept {
            lines: vec![format!("Integration PR sweep failed. {error}")],
            retry: Some(now + RETRY_SECONDS),
            watch: Vec::new(),
            cursor: record["cursor"].as_u64(),
        },
    );
    let staged = path.with_extension("new");
    let saved = json!({"key":key,"retry":swept.retry,"lines":swept.lines,"watch":swept.watch,"cursor":swept.cursor});
    fs::write(&staged, saved.to_string())?;
    fs::rename(staged, path)?;
    Ok(swept.lines)
}

pub(super) fn sweep(root: &Path, queue: &[(String, String)]) -> Vec<String> {
    let gh = GitHub {
        repository: REPO,
        executable: Path::new("gh"),
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    serial::checkout()
        .and_then(|repo| pass(root, &repo, &gh, queue, now, BATCH))
        .unwrap_or_else(|error| vec![format!("Integration PR sweep held. {error}")])
}

mod reader;
#[cfg(test)]
use reader::summary;
pub use reader::{check, integrations};

#[cfg(test)]
#[path = "retire_tests.rs"]
mod tests;
