use super::{Proposal, Result, proposal, redact, short};
use rusqlite::Connection;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

type SnapshotCache = HashMap<PathBuf, (i64, Vec<Proposal>)>;

fn code_extension(extension: &str) -> bool {
    matches!(
        extension,
        "rs" | "ts" | "tsx" | "js" | "jsx" | "svelte" | "py" | "go" | "java" | "rb" | "php" | "sh"
    )
}

fn buttons(text: &str) -> Vec<(String, String)> {
    let lower = text.to_ascii_lowercase();
    let mut output = Vec::new();
    for (start, _) in lower.match_indices("<button") {
        let after = lower.as_bytes().get(start + 7).copied();
        if !after.is_some_and(|byte| byte.is_ascii_whitespace() || byte == b'>') {
            continue;
        }
        let Some(relative_end) = lower[start..].find('>') else {
            continue;
        };
        let end = start + relative_end + 1;
        let tag = &text[start..end];
        let lower_tag = &lower[start..end];
        let handled = [
            "on:click",
            "on:pointer",
            "onclick",
            "type=\"submit\"",
            "type='submit'",
            "disabled",
            "aria-disabled",
            "form=",
            "{...",
            "bind:",
        ]
        .iter()
        .any(|attribute| lower_tag.contains(attribute));
        if handled {
            continue;
        }
        let label_end = lower[end..]
            .find("</button")
            .map_or(end + 80, |offset| end + offset);
        let label = text[end..label_end.min(text.len())]
            .split_whitespace()
            .take(12)
            .collect::<Vec<_>>()
            .join(" ");
        output.push((
            tag.chars().take(240).collect(),
            label.chars().take(100).collect(),
        ));
        if output.len() == 3 {
            break;
        }
    }
    output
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

pub(super) fn snapshot_checkout(root: &Path, session: &str, now: i64) -> Vec<Proposal> {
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
        let generated = text.is_some_and(|text| {
            let opening = text
                .lines()
                .take(20)
                .collect::<Vec<_>>()
                .join(" ")
                .to_ascii_lowercase();
            opening.contains("@generated")
                || opening.contains("code generated")
                || opening.contains("do not edit")
                || opening.contains("자동 생성")
        });
        let lines = bytes
            .as_ref()
            .map(|bytes| bytes.iter().filter(|byte| **byte == b'\n').count() as u64 + 1);
        let id = format!(
            "repo:{}:{}",
            short(&crate::storage::digest(display.as_bytes()), 16),
            session
        );
        if let Some(lines) = lines.filter(|lines| *lines > 500 && !generated) {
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
            && !generated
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
            && !generated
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
    for (path, recent, _) in &files {
        if !recent
            || !path
                .extension()
                .and_then(|value| value.to_str())
                .is_some_and(|extension| matches!(extension, "svelte" | "html" | "tsx" | "jsx"))
        {
            continue;
        }
        let Ok(text) = fs::read_to_string(path) else {
            continue;
        };
        let display = relative(path);
        for (tag, label) in buttons(&text) {
            let tag = redact(&tag, 240);
            let label = redact(&label, 100);
            let fingerprint = crate::storage::digest(format!("{display}:{tag}").as_bytes());
            output.push(proposal(
                format!("repo:{}:button", short(&fingerprint, 16)),
                "a visible button may promise an action without a way to perform it",
                vec![
                    format!("A recently changed source file {display} contains the literal button: {tag}."),
                    format!("Its nearby label is {label:?}; the literal tag has no click, pointer, submit, disabled, spread-prop, or form handler."),
                    "A script may still attach a listener through an external selector. Reject unless that possibility is absent from the supplied evidence or the control otherwise has a concrete no-action cost.".into(),
                ],
                format!("구조 냄새 · 처리기 없는 버튼 후보 · {display} · {}", short(&fingerprint, 8)),
                format!("{display}에 처리기가 보이지 않는 버튼 {label:?}이 있습니다."),
                60,
            ));
        }
    }
    for directory in directories {
        let Some(count) = super::binding::direct_files(&directory).filter(|count| *count > 40)
        else {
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

pub(super) fn snapshot_proposed(
    activity: &Connection,
    workspace: &Connection,
    now: i64,
) -> Result<Vec<Proposal>> {
    let since = now - 30 * 86_400;
    let checkouts = activity
        .prepare("SELECT checkout,MAX(session) FROM activity_event WHERE at>=?1 GROUP BY checkout ORDER BY MAX(at) DESC LIMIT 20")?
        .query_map([since], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut output = Vec::new();
    for (checkout, session) in checkouts {
        let root = Path::new(&checkout);
        if root.is_dir() {
            static CACHED: OnceLock<Mutex<SnapshotCache>> = OnceLock::new();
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
            let mut proposals = snapshot_checkout(root, &session, now);
            let task = super::task_title(workspace, &session)
                .map(|title| {
                    format!(
                        "The conversation's assigned task is titled: {}.",
                        super::redact(&title, 160)
                    )
                })
                .unwrap_or_else(|| {
                    "No assigned task title was available to the classifier.".into()
                });
            for proposal in &mut proposals {
                proposal.candidate.facts.push(task.clone());
            }
            cached.insert(root.to_path_buf(), (now, proposals.clone()));
            output.extend(proposals);
        }
    }
    Ok(output)
}
