use super::{
    Seen,
    detect::{self, Facts, Finding},
    short,
};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

pub(super) fn walk(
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

pub(super) fn direct_files(path: &Path) -> Option<u64> {
    Some(
        fs::read_dir(path)
            .ok()?
            .filter_map(std::result::Result::ok)
            .filter(|entry| entry.path().is_file())
            .count() as u64,
    )
}

pub(super) fn binding(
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
