mod binding;
mod detect;
mod judge;
mod records;
mod repository;

use binding::{binding, walk};
use repository::snapshot_proposed;

use super::{
    Result,
    types::{Command, Level, Reading, Request},
};
use judge::{Candidate, Judge};
use rusqlite::{Connection, OpenFlags, params};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    time::Duration,
};

const SOURCE: &str = "smells";
const ACTIVE_SECONDS: i64 = 3600;
const SHOW_LIMIT: usize = 3;

#[derive(Clone, Debug)]
struct Seen {
    checkout: String,
    kind: &'static str,
    language: Option<&'static str>,
    subject: String,
    inside: bool,
    fingerprint: String,
}

fn language(value: Option<String>) -> Option<&'static str> {
    match value.as_deref()? {
        "Python" => Some("Python"),
        "JavaScript" => Some("JavaScript"),
        "TypeScript" => Some("TypeScript"),
        "Ruby" => Some("Ruby"),
        "PHP" => Some("PHP"),
        "Perl" => Some("Perl"),
        "Shell" => Some("Shell"),
        "Rust" => Some("Rust"),
        "Go" => Some("Go"),
        "Java" => Some("Java"),
        _ => None,
    }
}

fn local_path(root: &Path) -> Option<PathBuf> {
    let canonical = crate::conversations::input_db_path();
    root.join(canonical.file_name()?)
        .is_file()
        .then(|| root.join(canonical.file_name().unwrap()))
        .or_else(|| canonical.is_file().then_some(canonical))
}

fn recent(db: &Connection, now: i64) -> Result<Vec<Seen>> {
    let since = now - ACTIVE_SECONDS;
    db.prepare("SELECT checkout,kind,language,subject,inside,fingerprint FROM activity_event WHERE at>=?1 ORDER BY id DESC LIMIT 5000")?
        .query_map([since], |row| {
            let kind: String = row.get(1)?;
            let inside: i64 = row.get(4)?;
            Ok(Seen {
                checkout: row.get(0)?,
                kind: if kind == "command" { "command" } else { "file" },
                language: language(row.get(2)?),
                subject: row.get(3)?,
                inside: inside != 0,
                fingerprint: row.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(Into::into)
}

pub(super) fn short(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

pub(super) fn redact(text: &str, limit: usize) -> String {
    let mut words = Vec::new();
    for word in text.split_whitespace() {
        let secret_shape = word.contains('=')
            || word.contains("://")
            || word.starts_with("sk-")
            || word.starts_with("ghp_")
            || (word.len() > 24 && word.chars().any(|character| character.is_ascii_digit()));
        words.push(if secret_shape { "[removed]" } else { word });
        if words.len() == 48 {
            break;
        }
    }
    short(&words.join(" "), limit)
}

fn clean(text: &str, limit: usize) -> String {
    let mut output = String::new();
    let mut spaced = false;
    for character in text.chars() {
        let character = if character.is_control()
            || super::duty::generated::hidden(character)
            || character.is_whitespace()
        {
            ' '
        } else {
            character
        };
        if character == ' ' {
            if !spaced && !output.is_empty() {
                output.push(' ');
            }
            spaced = true;
        } else {
            output.push(character);
            spaced = false;
            if output.chars().count() == limit {
                break;
            }
        }
    }
    output.trim().chars().take(limit).collect()
}

fn prior_occurrences(db: &Connection, subject: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_occurrences WHERE source=?1 AND subject=?2 AND ended_at IS NOT NULL)",
        params![SOURCE, subject],
        |row| row.get(0),
    )?)
}

fn ensure_source(db: &Connection, at: &str) -> Result<()> {
    db.execute(
        "INSERT OR IGNORE INTO workspace_sessions(id,document) VALUES(?1,?2)",
        params![
            SOURCE,
            json!({"id":SOURCE,"engine":"watch","provider_session":"controller:smells","label":"구조 냄새","registered_at":at}).to_string()
        ],
    )?;
    Ok(())
}

#[derive(Clone)]
pub(super) struct Proposal {
    pub(super) candidate: Candidate,
    pub(super) subject: String,
    pub(super) summary: String,
    pub(super) severity: u64,
}

pub(super) fn proposal(
    id: String,
    hint: &str,
    facts: Vec<String>,
    subject: String,
    summary: String,
    severity: u64,
) -> Proposal {
    Proposal {
        candidate: Candidate {
            id,
            hint: hint.into(),
            facts,
        },
        subject: clean(&subject, 120),
        summary: clean(&summary, 280),
        severity,
    }
}

pub(super) fn task_title(db: &Connection, session: &str) -> Option<String> {
    let document: String = db
        .query_row(
            "SELECT tasks.document FROM workspace_threads JOIN tasks ON tasks.id=json_extract(workspace_threads.target,'$.id') WHERE workspace_threads.session=?1 AND json_extract(workspace_threads.target,'$.kind')='task' ORDER BY workspace_threads.revision DESC LIMIT 1",
            [session],
            |row| row.get(0),
        )
        .ok()?;
    let value: Value = serde_json::from_str(&document).ok()?;
    value["revisions"]
        .as_array()?
        .last()?
        .get("title")?
        .as_str()
        .map(str::to_owned)
}

fn activity_scope(
    activity: &Connection,
    workspace: &Connection,
    now: i64,
) -> Result<Vec<Proposal>> {
    let rows = activity
        .prepare("SELECT session,checkout,subject,kind,executable FROM activity_event WHERE at>=?1 ORDER BY id DESC LIMIT 1000")?
        .query_map([now - 6 * 3600], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, Option<String>>(4)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut sessions: BTreeMap<
        String,
        (
            String,
            std::collections::BTreeSet<String>,
            std::collections::BTreeSet<String>,
        ),
    > = BTreeMap::new();
    for (session, checkout, subject, kind, executable) in rows {
        let entry = sessions
            .entry(session)
            .or_insert_with(|| (checkout, Default::default(), Default::default()));
        entry.1.insert(format!("{kind}:{subject}"));
        if let Some(executable) = executable {
            entry.2.insert(executable);
        }
    }
    let mut output = Vec::new();
    for (session, (checkout, actions, programs)) in sessions {
        let areas: std::collections::BTreeSet<&str> = actions
            .iter()
            .filter_map(|action| {
                action
                    .split_once(':')
                    .map(|(_, path)| path.split('/').next().unwrap_or(path))
            })
            .filter(|area| !area.is_empty())
            .collect();
        if actions.len() < 4 || (areas.len() < 2 && actions.len() < 6) {
            continue;
        }
        let sample = actions
            .iter()
            .take(8)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        let programs = programs.into_iter().collect::<Vec<_>>().join(", ");
        let title = task_title(workspace, &session)
            .map(|title| {
                format!(
                    "The conversation's assigned task is titled: {}.",
                    redact(&title, 160)
                )
            })
            .unwrap_or_else(|| "No assigned task title was available to the classifier.".into());
        let fingerprint =
            crate::storage::digest(format!("{session}:{checkout}:{sample}").as_bytes());
        let recurrent = crate::storage::digest(format!("{checkout}:{sample}").as_bytes());
        output.push(proposal(
            format!("scope:{}", short(&fingerprint, 16)),
            "one work session may be crossing boundaries or optimizing the wrong layer",
            vec![
                format!("One recent session touched {} normalized actions across {} top-level areas: {sample}.", actions.len(), areas.len()),
                format!("Programs observed were {}; no command arguments or file contents were retained.", if programs.is_empty() { "unspecified" } else { &programs }),
                title,
                "Judge only when the changed areas and supplied task title show a concrete boundary or priority cost.".into(),
            ],
            format!("구조 냄새 · 작업 범위 · {}", short(&recurrent, 12)),
            format!("최근 한 대화가 서로 다른 {} 영역의 파일 {}개를 건드렸습니다.", areas.len(), actions.len()),
            65,
        ));
    }
    Ok(output)
}

fn proposed(activity: &Connection, workspace: &Connection, now: i64) -> Result<Vec<Proposal>> {
    let mut grouped: BTreeMap<String, Proposal> = BTreeMap::new();
    let mut repositories: HashMap<String, HashMap<String, u64>> = HashMap::new();
    for seen in recent(activity, now)? {
        let extensions = repositories
            .entry(seen.checkout.clone())
            .or_insert_with(|| {
                let mut relative = String::new();
                let mut extensions = HashMap::new();
                let mut left = 20_000;
                walk(
                    Path::new(&seen.checkout),
                    &mut relative,
                    &mut extensions,
                    &mut left,
                );
                extensions
            });
        let Some((subject, summary, rule, severity, fingerprint)) = binding(&seen, extensions)
        else {
            continue;
        };
        let hint = match rule.as_str() {
            "external-script" => {
                "an unrecorded script outside the repository may violate a work boundary"
            }
            "long-file" => "a recently changed file exceeds the documented length rule",
            "long-name" => "a recently changed name is unusually long",
            "crowded-directory" => "a recently changed directory is crowded",
            _ => "a recently changed file uses a format rare in this repository",
        };
        let candidate = Candidate {
            id: format!("activity:{}:{}", rule, short(&fingerprint, 12)),
            hint: hint.into(),
            facts: vec![
                summary.clone(),
                format!("Rule: {rule}. The repository's existing file-length rule is 500 lines."),
            ],
        };
        let subject = clean(&subject, 120);
        let summary = clean(&summary, 280);
        let entry = grouped
            .entry(fingerprint.clone())
            .or_insert_with(|| Proposal {
                candidate,
                subject,
                summary,
                severity,
            });
        entry.severity = entry.severity.max(severity);
    }
    for proposal in activity_scope(activity, workspace, now)?
        .into_iter()
        .chain(snapshot_proposed(activity, workspace, now)?)
        .chain(records::proposed(workspace, now)?)
    {
        if !grouped
            .values()
            .any(|existing| existing.subject == proposal.subject)
        {
            grouped.insert(format!("extra:{}", proposal.candidate.id), proposal);
        }
    }
    let mut output: Vec<_> = grouped.into_values().collect();
    output.sort_by(|a, b| {
        b.severity
            .cmp(&a.severity)
            .then_with(|| a.subject.cmp(&b.subject))
    });
    output.truncate(SHOW_LIMIT * 3);
    Ok(output)
}

fn adjudicate(
    root: &Path,
    proposals: Vec<Proposal>,
    now: i64,
) -> (Vec<(String, String)>, Option<String>) {
    if proposals.is_empty() {
        return (Vec::new(), None);
    }
    let judge = judge::Decisions::new();
    let identity = judge.identity();
    adjudicate_with(proposals, judge, root, now, identity)
}

fn adjudicate_with(
    proposals: Vec<Proposal>,
    mut judge: impl Judge,
    root: &Path,
    now: i64,
    identity: String,
) -> (Vec<(String, String)>, Option<String>) {
    let mut cache = judge::Cache::load(root, now);
    let mut accepted = Vec::new();
    let mut failure: Option<String> = None;
    for proposal in proposals {
        let key = judge::Cache::key(&proposal.candidate, &identity);
        let verdict = match cache.lookup(&key, now) {
            Some(judge::Cached::Verdict(verdict)) => Some(verdict),
            Some(judge::Cached::Failed) => {
                failure = Some("이전 판정 요청이 실패해 잠시 다시 시도하지 않습니다.".into());
                None
            }
            None if cache.allow(48) => match judge.decide(&proposal.candidate) {
                Ok(verdict) => {
                    cache.record(key, Some(&verdict), now, 7 * 86_400, false);
                    Some(verdict)
                }
                Err(error) => {
                    failure = Some(error.to_string());
                    cache.record(key, None, now, 0, true);
                    None
                }
            },
            None => {
                failure = Some("The daily smell-classification budget is exhausted.".into());
                None
            }
        };
        let shown = verdict
            .as_ref()
            .filter(|verdict| judge::accepted(verdict))
            .and_then(|verdict| {
                judge::cited(verdict)
                    .into_iter()
                    .find_map(|index| proposal.candidate.facts.get(index))
            });
        if let Some(fact) = shown {
            accepted.push((
                proposal.subject,
                clean(&format!("{} · {}", proposal.summary, fact), 300),
            ));
            if accepted.len() == SHOW_LIMIT {
                break;
            }
        }
    }
    if let Err(error) = cache.save() {
        failure.get_or_insert_with(|| error.to_string());
    }
    (accepted, failure)
}

fn publish(
    root: &Path,
    mut accepted: Vec<(String, String)>,
    failure: Option<String>,
) -> Result<()> {
    let mut db = crate::storage::database(&root.join("journal.sqlite3"))?;
    let tx = crate::journal::store::begin(&mut db)?;
    let at: String = tx.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |row| {
        row.get(0)
    })?;
    ensure_source(&tx, &at)?;
    let mut readings = Vec::new();
    for (subject, summary) in accepted.drain(..) {
        let summary = if prior_occurrences(&tx, &subject)? {
            short(&format!("재발 · {summary}"), 300)
        } else {
            summary
        };
        readings.push(Reading {
            subject,
            level: Level::Attention,
            summary,
        });
    }
    if let Some(error) = failure {
        readings.truncate(SHOW_LIMIT - 1);
        readings.push(Reading {
            subject: "구조 냄새 분류기 상태".into(),
            level: Level::Unknown,
            summary: clean(
                &format!("새 후보를 판정하지 못했습니다: {error}. 후보는 표시하지 않았습니다."),
                300,
            ),
        });
    }
    let request = Request {
        key: format!("smells-refresh-{at}"),
        actor: SOURCE.into(),
        acting: None,
        command: Command::Observe {
            valid_seconds: 300,
            unknown_seconds: Some(300),
            settle_seconds: Some(60),
            readings,
            edit_reading: None,
        },
    };
    super::readings::observe(&tx, &request, &at)?;
    tx.commit()?;
    Ok(())
}

fn tick_inner(root: &Path) -> Result<()> {
    let Some(activity_path) = local_path(root) else {
        return Ok(());
    };
    let activity = Connection::open_with_flags(activity_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let now: i64 = activity.query_row("SELECT unixepoch('now')", [], |row| row.get(0))?;
    let workspace = crate::storage::read_database(&root.join("journal.sqlite3"))?;
    let proposals = proposed(&activity, &workspace, now)?;
    drop(workspace);
    let (accepted, failure) = adjudicate(root, proposals, now);
    publish(root, accepted, failure)
}

pub fn tick(root: &Path) -> Result<Option<Duration>> {
    tick_inner(root)?;
    Ok(Some(Duration::from_secs(60)))
}

pub fn retro_lines(db: &Connection) -> Result<Vec<String>> {
    let rows = db
        .prepare("SELECT subject,summary FROM workspace_readings WHERE source=?1 ORDER BY subject")?
        .query_map([SOURCE], |row| {
            Ok(format!(
                "{}: {}",
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

#[cfg(test)]
mod tests;
