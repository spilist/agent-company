mod detect;
mod judge;

use std::sync::{Mutex, OnceLock};

use super::{
    Result,
    types::{Command, Level, Reading, Request},
};
use detect::{Facts, Finding};
use judge::{Candidate, Judge};
use rusqlite::{Connection, OpenFlags, params};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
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
    let beside = root.join("codex-inputs.sqlite3");
    beside.is_file().then_some(beside).or_else(|| {
        std::env::var_os("HOME")
            .map(|home| PathBuf::from(home).join(".local/state/agent-company/codex-inputs.sqlite3"))
            .filter(|path| path.is_file())
    })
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

fn walk(
    root: &Path,
    relative: &mut String,
    extensions: &mut HashMap<String, u64>,
    left: &mut usize,
) {
    if *left == 0 {
        return;
    }
    *left -= 1;
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if matches!(name.as_str(), ".git" | "target" | "node_modules" | ".tools") {
            continue;
        }
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let old = relative.len();
        if !relative.is_empty() {
            relative.push('/');
        }
        relative.push_str(&name);
        if file_type.is_dir() {
            walk(&path, relative, extensions, left);
        } else if file_type.is_file()
            && let Some(extension) = path.extension().and_then(|value| value.to_str())
        {
            *extensions
                .entry(extension.to_ascii_lowercase())
                .or_default() += 1;
        }
        relative.truncate(old);
    }
}

fn line_count(path: &Path) -> Option<u64> {
    let metadata = fs::metadata(path).ok()?;
    if metadata.len() > 4 * 1024 * 1024 {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    Some(bytes.iter().filter(|byte| **byte == b'\n').count() as u64 + 1)
}

fn direct_files(path: &Path) -> Option<u64> {
    Some(
        fs::read_dir(path)
            .ok()?
            .filter_map(std::result::Result::ok)
            .filter(|entry| entry.path().is_file())
            .count() as u64,
    )
}

fn short(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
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

fn binding(
    seen: &Seen,
    extensions: &HashMap<String, u64>,
) -> Option<(String, String, String, u64, String)> {
    let root = PathBuf::from(&seen.checkout);
    if !root.is_dir() {
        return None;
    }
    let path = if seen.inside {
        root.join(&seen.subject)
    } else {
        root.clone()
    };
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase);
    let facts = Facts {
        kind: seen.kind,
        language: seen.language,
        inside: seen.inside,
        file_lines: seen.inside.then(|| line_count(&path)).flatten(),
        name_chars: seen
            .inside
            .then(|| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .map(|name| name.chars().count() as u64)
            })
            .flatten(),
        extension_count: extension
            .as_ref()
            .and_then(|ext| extensions.get(ext).copied()),
        directory_files: seen
            .inside
            .then(|| path.parent().and_then(direct_files))
            .flatten(),
    };
    let Finding { rule, severity } = detect::classify(&facts)?;
    let label = match rule {
        "external-script" => format!("저장소 밖 {} 실행", seen.language.unwrap_or("스크립트")),
        "long-file" => "긴 파일".into(),
        "long-name" => "긴 파일 이름".into(),
        "crowded-directory" => "한 폴더의 많은 파일".into(),
        _ => "새 파일 형식".into(),
    };
    let subject = short(
        &format!("구조 냄새 · {label} · {}", short(&seen.subject, 40)),
        120,
    );
    let summary = match rule {
        "external-script" => format!(
            "최근 한 시간 안에 저장소 밖 {}을(를) 실행했습니다: {}. 위치와 필요성을 확인하세요.",
            seen.language.unwrap_or("스크립트"),
            seen.subject
        ),
        "long-file" => format!(
            "{}은 {}줄이며 기존 500줄 규칙을 넘습니다.",
            seen.subject,
            facts.file_lines.unwrap_or(0)
        ),
        "long-name" => format!(
            "{}의 이름이 {}자입니다.",
            seen.subject,
            facts.name_chars.unwrap_or(0)
        ),
        "crowded-directory" => format!(
            "{} 폴더에 파일이 {}개 있습니다.",
            seen.subject,
            facts.directory_files.unwrap_or(0)
        ),
        _ => format!(
            "{}은 이 저장소에서 드문 {} 형식입니다.",
            seen.subject,
            extension.unwrap_or_default()
        ),
    };
    Some((
        subject,
        short(&summary, 280),
        rule.into(),
        severity,
        seen.fingerprint.clone(),
    ))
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
struct Proposal {
    candidate: Candidate,
    subject: String,
    summary: String,
    severity: u64,
}

fn proposal(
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

fn code_extension(extension: &str) -> bool {
    matches!(
        extension,
        "rs" | "ts" | "tsx" | "js" | "jsx" | "svelte" | "py" | "go" | "java" | "rb" | "php" | "sh"
    )
}

fn comment_counts(text: &str) -> (u64, u64) {
    let mut comment = 0;
    let mut code = 0;
    for line in text.lines() {
        let line = line.trim_start();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("//")
            || line.starts_with('#')
            || line.starts_with("/*")
            || line.starts_with('*')
            || line.starts_with("<!--")
            || (line.starts_with("--") && !line.starts_with("-->"))
        {
            comment += 1;
        } else {
            code += 1;
        }
    }
    (comment, code)
}

fn snapshot_checkout(root: &Path, session: &str, now: i64) -> Vec<Proposal> {
    let mut files = Vec::new();
    let mut directories = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    let mut left = 20_000usize;
    while let Some((directory, depth)) = stack.pop() {
        if left == 0 || depth > 16 {
            break;
        }
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            left = left.saturating_sub(1);
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if file_type.is_dir() {
                if !matches!(
                    name.as_str(),
                    ".git" | "target" | "node_modules" | ".tools" | "dist" | "build"
                ) {
                    stack.push((path, depth + 1));
                }
            } else if file_type.is_file()
                && path
                    .extension()
                    .and_then(|value| value.to_str())
                    .is_some_and(|extension| code_extension(&extension.to_ascii_lowercase()))
            {
                let Ok(metadata) = fs::metadata(&path) else {
                    continue;
                };
                let recent = metadata
                    .modified()
                    .ok()
                    .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                    .is_some_and(|duration| duration.as_secs() as i64 >= now - 7 * 86_400);
                files.push((path, recent, metadata.len()));
            }
        }
        directories.push(directory);
    }
    let mut extensions: HashMap<String, u64> = HashMap::new();
    for (path, _, _) in &files {
        if let Some(extension) = path.extension().and_then(|value| value.to_str()) {
            *extensions
                .entry(extension.to_ascii_lowercase())
                .or_default() += 1;
        }
    }
    let relative = |path: &Path| {
        path.strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .into_owned()
    };
    files.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(&right.0)));
    let mut output = Vec::new();
    let mut read_budget = 64 * 1024 * 1024usize;
    for (path, recent, size) in &files {
        let display = relative(path);
        let bytes = if *size <= 2 * 1024 * 1024 && *size as usize <= read_budget {
            read_budget -= *size as usize;
            fs::read(path).ok()
        } else {
            None
        };
        let text = bytes
            .as_deref()
            .and_then(|bytes| std::str::from_utf8(bytes).ok());
        let lines = bytes
            .as_ref()
            .map(|bytes| bytes.iter().filter(|byte| **byte == b'\n').count() as u64 + 1);
        let id = format!(
            "repo:{}:{}",
            short(&crate::storage::digest(display.as_bytes()), 16),
            session
        );
        if let Some(lines) = lines.filter(|lines| *lines > 500) {
            output.push(proposal(
                format!("{id}:long-file"),
                "a hand-visible file exceeds the documented length rule",
                vec![
                    format!("{display} has {lines} lines and exceeds the existing 500-line rule."),
                    "This is current source in the registered checkout; no generated-file exemption is supplied." .into(),
                ],
                format!("구조 냄새 · 긴 파일 · {}", short(&display, 40)),
                format!("{display}은 {lines}줄이며 기존 500줄 규칙을 넘습니다."),
                80,
            ));
        }
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.chars().count() > 80)
        {
            output.push(proposal(
                format!("{id}:long-name"),
                "a source name may describe history instead of one stable concept",
                vec![
                    format!("The current source path {display} has a filename longer than 80 characters."),
                    "The name is hand-visible source rather than a generated artifact or lock entry.".into(),
                ],
                format!("구조 냄새 · 긴 이름 · {}", short(&display, 40)),
                format!("{display}의 파일 이름이 80자를 넘습니다."),
                70,
            ));
        }
        if let Some((comment, code)) = text.map(comment_counts)
            && comment >= 300
            && comment > code.saturating_mul(2)
        {
            output.push(proposal(
                format!("{id}:comments"),
                "a source file may use comments as an investigation log",
                vec![
                    format!("{display} has {comment} comment lines and {code} non-comment lines."),
                    "The source file is current and hand-maintained rather than marked generated.".into(),
                ],
                format!("구조 냄새 · 주석 비중 · {}", short(&display, 40)),
                format!("{display}에 주석 {comment}줄과 코드 {code}줄이 있어 설명이 코드에 뒤섞여 있습니다."),
                75,
            ));
        }
        if *recent
            && let Some(extension) = path.extension().and_then(|value| value.to_str())
            && extensions
                .get(&extension.to_ascii_lowercase())
                .copied()
                .unwrap_or_default()
                <= 2
            && lines.is_some_and(|lines| lines >= 40)
        {
            output.push(proposal(
                format!("{id}:format"),
                "a recently changed file may introduce an unexplained format",
                vec![
                    format!("{display} was modified in the last seven days."),
                    format!("Only {} source files in this checkout use .{}; this file has at least 40 lines.", extensions.get(&extension.to_ascii_lowercase()).copied().unwrap_or_default(), extension),
                ],
                format!("구조 냄새 · 드문 형식 · {}", short(&display, 40)),
                format!("{display}은 최근 바뀐 드문 .{extension} 형식 파일입니다."),
                55,
            ));
        }
    }
    for directory in directories {
        let Some(count) = direct_files(&directory).filter(|count| *count > 40) else {
            continue;
        };
        let display = relative(&directory);
        let display = if display.is_empty() {
            "<checkout root>"
        } else {
            display.as_str()
        };
        output.push(proposal(
            format!(
                "repo:{}:crowded",
                crate::storage::digest(display.as_bytes())
            ),
            "a directory may be growing without a useful boundary",
            vec![
                format!("The current directory {display} has {count} direct files."),
                "The scan counted files only here, not recursively or in a generated directory."
                    .into(),
            ],
            format!("구조 냄새 · 많은 파일 · {}", short(display, 40)),
            format!("{display}에 바로 아래 파일이 {count}개 있습니다."),
            60,
        ));
    }
    output
}

fn task_title(db: &Connection, session: &str) -> Option<String> {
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
            .map(|title| format!("The conversation's assigned task is titled: {title}."))
            .unwrap_or_else(|| "No assigned task title was available to the classifier.".into());
        let fingerprint =
            crate::storage::digest(format!("{session}:{checkout}:{sample}").as_bytes());
        output.push(proposal(
            format!("scope:{}", short(&fingerprint, 16)),
            "one work session may be crossing boundaries or optimizing the wrong layer",
            vec![
                format!("One recent session touched {} normalized actions across {} top-level areas: {sample}.", actions.len(), areas.len()),
                format!("Programs observed were {}; no command arguments or file contents were retained.", if programs.is_empty() { "unspecified" } else { &programs }),
                title,
                "Judge only when the changed areas and supplied task title show a concrete boundary or priority cost.".into(),
            ],
            format!("구조 냄새 · 작업 범위 · {}", short(&session, 12)),
            format!("최근 한 대화가 서로 다른 {} 영역의 파일 {}개를 건드렸습니다.", areas.len(), actions.len()),
            65,
        ));
    }
    Ok(output)
}

fn snapshot_proposed(activity: &Connection, now: i64) -> Result<Vec<Proposal>> {
    let since = now - 30 * 86_400;
    let checkouts = activity
        .prepare("SELECT checkout,MAX(session) FROM activity_event WHERE at>=?1 GROUP BY checkout ORDER BY MAX(at) DESC LIMIT 20")?
        .query_map([since], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut output = Vec::new();
    for (checkout, session) in checkouts {
        let root = Path::new(&checkout);
        if root.is_dir() {
            static CACHED: OnceLock<Mutex<HashMap<PathBuf, (i64, Vec<Proposal>)>>> =
                OnceLock::new();
            let mut cached = CACHED
                .get_or_init(|| Mutex::new(HashMap::new()))
                .lock()
                .unwrap();
            if let Some((at, proposals)) = cached.get(root)
                && now - *at < 15 * 60
            {
                output.extend(proposals.clone());
                continue;
            }
            let proposals = snapshot_checkout(root, &session, now);
            cached.insert(root.to_path_buf(), (now, proposals.clone()));
            output.extend(proposals);
        }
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
            id: format!("activity:{}:{}", rule, &fingerprint[..12]),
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
        .chain(snapshot_proposed(activity, now)?)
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
    match judge::OpenAi::from_vault(root) {
        Ok(judge) => {
            let identity = judge.identity();
            adjudicate_with(proposals, judge, root, now, identity)
        }
        Err(error) => (Vec::new(), Some(error.to_string())),
    }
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
        if verdict.as_ref().is_some_and(judge::accepted) {
            let reason = verdict.unwrap().reason;
            accepted.push((
                proposal.subject,
                clean(&format!("{} · {}", proposal.summary, reason), 300),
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
mod tests {
    use super::*;
    use rusqlite::params;

    #[test]
    fn shared_reading_disappears_and_recurs_with_same_subject() {
        let root = tempfile::tempdir().unwrap();
        super::super::store::initialize(root.path()).unwrap();
        let subject = "구조 냄새 · 저장소 밖 Python 실행 · abcdef".to_string();
        let summary = "위치와 필요성을 확인하세요.".to_string();
        publish(root.path(), vec![(subject.clone(), summary.clone())], None).unwrap();
        let db = crate::storage::database(&root.path().join("journal.sqlite3")).unwrap();
        let first: String = db
            .query_row(
                "SELECT summary FROM workspace_readings WHERE source=?1 AND subject=?2",
                params![SOURCE, subject],
                |row| row.get(0),
            )
            .unwrap();
        assert!(!first.starts_with("재발"));
        assert!(
            retro_lines(&db)
                .unwrap()
                .iter()
                .any(|line| line.contains("abcdef"))
        );
        drop(db);

        publish(root.path(), Vec::new(), None).unwrap();
        let db = crate::storage::database(&root.path().join("journal.sqlite3")).unwrap();
        assert!(db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_occurrences WHERE source=?1 AND subject=?2 AND ended_at IS NOT NULL)", params![SOURCE, subject], |row| row.get::<_, bool>(0)).unwrap());
        drop(db);

        publish(root.path(), vec![(subject.clone(), summary)], None).unwrap();
        let db = crate::storage::database(&root.path().join("journal.sqlite3")).unwrap();
        let again: String = db
            .query_row(
                "SELECT summary FROM workspace_readings WHERE source=?1 AND subject=?2",
                params![SOURCE, subject],
                |row| row.get(0),
            )
            .unwrap();
        assert!(again.starts_with("재발"));
    }
    #[test]
    fn current_repository_checks_find_long_and_comment_heavy_source() {
        let checkout = tempfile::tempdir().unwrap();
        let source = checkout.path().join("large.rs");
        let mut text = String::from("fn main() {}\n");
        text.push_str(&"// repeated investigation note\n".repeat(400));
        text.push_str(&"let value = 1;\n".repeat(101));
        std::fs::write(&source, text).unwrap();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let found = snapshot_checkout(checkout.path(), "s", now);
        assert!(
            found
                .iter()
                .any(|proposal| proposal.candidate.id.ends_with(":long-file"))
        );
        assert!(
            found
                .iter()
                .any(|proposal| proposal.candidate.id.ends_with(":comments"))
        );
    }
}
