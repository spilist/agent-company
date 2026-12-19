use regex::Regex;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::LazyLock,
};

mod catalog;
mod expressions;
mod source;
mod workspace;
pub use catalog::validate_catalog;
pub use source::audit_source;
pub use workspace::audit_workspace;
#[cfg(test)]
mod tests;

static ID_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9-]*$").expect("valid notice id pattern"));
static ERROR_STRONG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\b(failed|unavailable|not found|not kept|not saved|not open|refused|disconnected|no confirmed receipt|no active receiver|nothing was pasted|clipboard access|did not|could not|couldn't|not answering|not accepted|limit reached|is missing|missing from|unreachable|error)\b"#)
        .expect("valid notice error pattern")
});
static ERROR_START: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(could not|cannot|can't|couldn't|failure|problem|error|unavailable|failed|missing|refused|not found)")
        .expect("valid notice start pattern")
});
static ERROR_IDENTIFIER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(error|problem|failure|failed|warning|unavailable)")
        .expect("valid notice identifier pattern")
});
static DATA_NOTICE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?:data-notice["']?\s*[=:,]\s*["']|dataset\.notice\s*=\s*["'])([a-z0-9-]+)["']"#)
        .expect("valid data-notice pattern")
});

const FORBIDDEN_CLASSES: &[&str] = &[
    "problem", "failure", "failed", "warning", "stale", "unkept", "alert", "error", "banner",
    "undo",
];
const VOID_TAGS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

#[derive(Debug, Clone)]
pub struct Issue {
    pub file: String,
    pub line: usize,
    pub message: String,
}

#[derive(Debug, Clone)]
pub enum Lifetime {
    Cause,
    NextInput,
    Time(f64),
    FirstOf(Vec<Trigger>),
}

#[derive(Debug, Clone)]
pub struct Trigger {
    pub kind: String,
    pub ms: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct NoticeEntry {
    pub role: String,
    pub lifetime: Lifetime,
    #[allow(dead_code)]
    pub where_: String,
    pub disappears: String,
}

#[derive(Debug, Default)]
pub struct Audit {
    pub entries: BTreeMap<String, NoticeEntry>,
    #[allow(dead_code)]
    pub referenced: Vec<String>,
    pub issues: Vec<Issue>,
}

fn blank(value: Option<&Value>) -> bool {
    !matches!(value, Some(Value::String(text)) if !text.trim().is_empty())
}

fn error_text(text: &str) -> bool {
    let value = text.trim();
    !value.is_empty() && (ERROR_START.is_match(value) || ERROR_STRONG.is_match(value))
}

fn positive_ms(value: Option<&Value>) -> Option<f64> {
    value
        .and_then(Value::as_f64)
        .filter(|number| number.is_finite() && *number > 0.0)
}

fn lifetime_text(lifetime: &Lifetime) -> String {
    match lifetime {
        Lifetime::Cause => "cause resolved".into(),
        Lifetime::NextInput => "next input".into(),
        Lifetime::Time(ms) => format_ms(*ms),
        Lifetime::FirstOf(triggers) => triggers
            .iter()
            .map(|trigger| match trigger.kind.as_str() {
                "time" => format_ms(trigger.ms.unwrap_or_default()),
                _ => "next input".to_owned(),
            })
            .collect::<Vec<_>>()
            .join(" or "),
    }
}

fn format_ms(ms: f64) -> String {
    if ms.fract() == 0.0 {
        format!("{} ms", ms as u64)
    } else {
        format!("{ms} ms")
    }
}

pub fn run(args: &[String]) -> Result<bool, String> {
    let mut list = false;
    let mut dir: Option<PathBuf> = None;
    for arg in args {
        if arg == "--list" {
            list = true;
        } else if arg.starts_with('-') {
            return Err(format!("unknown option {arg}\n{}", super::USAGE));
        } else if dir.replace(PathBuf::from(arg)).is_some() {
            return Err(format!("one directory only\n{}", super::USAGE));
        }
    }
    let root = match dir {
        Some(path) => path,
        None if Path::new("src/notices.json").is_file() => PathBuf::from("src"),
        None if Path::new("web/src/notices.json").is_file() => PathBuf::from("web/src"),
        None => return Err("cannot find src/notices.json; pass the web/src directory".into()),
    };
    let audit = audit_workspace(&root).map_err(|error| error.to_string())?;
    if list {
        println!("| id | role | lifetime | disappears |");
        println!("|---|---|---|---|");
        for (id, entry) in &audit.entries {
            println!(
                "| {id} | {} | {} | {} |",
                entry.role,
                lifetime_text(&entry.lifetime),
                entry.disappears.replace('|', "\\|")
            );
        }
        let blank = audit
            .entries
            .values()
            .filter(|entry| entry.disappears.trim().is_empty())
            .count();
        println!(
            "\n{} notices; {blank} without a lifetime condition.",
            audit.entries.len()
        );
    }
    for issue in &audit.issues {
        eprintln!("{}:{}: {}", issue.file, issue.line, issue.message);
    }
    if !audit.issues.is_empty() {
        eprintln!(
            "\nNotice guard found {} issue{}.",
            audit.issues.len(),
            if audit.issues.len() == 1 { "" } else { "s" }
        );
        return Ok(false);
    }
    if !list {
        println!(
            "Notice guard passed: {} catalog entries, every notice has a lifetime.",
            audit.entries.len()
        );
    }
    Ok(true)
}
