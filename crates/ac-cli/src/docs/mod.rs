mod generated;

use serde::Serialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Violation {
    pub rule: String,
    pub message: String,
}

impl Violation {
    fn new(rule: &str, message: &str) -> Self {
        Self {
            rule: rule.into(),
            message: message.into(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub path: PathBuf,
    pub errors: Vec<Violation>,
}

pub fn parse_frontmatter(markdown: &str) -> Result<Value, String> {
    let mut lines = markdown
        .strip_prefix('\u{feff}')
        .unwrap_or(markdown)
        .lines();
    if lines.next() != Some("---") {
        return Err("문서 시작에 ---로 구분한 YAML 프론트매터를 작성해야 한다.".into());
    }
    let mut yaml = String::new();
    for line in lines {
        if line == "---" {
            return serde_saphyr::from_str(&yaml)
                .map_err(|error| format!("유효한 YAML 프론트매터를 작성해야 한다: {error}"));
        }
        yaml.push_str(line);
        yaml.push('\n');
    }
    Err("YAML 프론트매터를 ---로 닫아야 한다.".into())
}

pub fn check_paths(paths: &[PathBuf]) -> io::Result<Vec<Report>> {
    let mut files = BTreeSet::new();
    for path in paths {
        collect(path, &mut files)?;
    }
    if files.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "no Markdown documents selected",
        ));
    }
    let mut reports = Vec::new();
    let mut identities = BTreeMap::<String, PathBuf>::new();
    for path in files {
        let markdown = fs::read_to_string(&path)?;
        let errors = match parse_frontmatter(&markdown) {
            Err(message) => vec![Violation::new("document.frontmatter", &message)],
            Ok(doc) => {
                let mut errors = generated::check(&doc);
                if let Some(id) = doc.get("id").and_then(Value::as_str)
                    && let Some(previous) = identities.insert(id.into(), path.clone())
                {
                    errors.push(Violation::new(
                        "document.unique-id",
                        &format!("문서 ID는 고유해야 한다: {id} ({})", previous.display()),
                    ));
                }
                errors
            }
        };
        reports.push(Report { path, errors });
    }
    Ok(reports)
}

fn collect(path: &Path, files: &mut BTreeSet<PathBuf>) -> io::Result<()> {
    let metadata = fs::metadata(path)?;
    if metadata.is_dir() {
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            if !entry.file_type()?.is_symlink() {
                collect(&entry.path(), files)?;
            }
        }
    } else if metadata.is_file() && path.extension().is_some_and(|value| value == "md") {
        files.insert(path.canonicalize()?);
    }
    Ok(())
}

fn read<'a>(doc: &'a Value, path: &[&str]) -> &'a Value {
    path.iter()
        .try_fold(doc, |value, key| value.get(*key))
        .unwrap_or(&Value::Null)
}

fn nonempty_text(value: &Value) -> bool {
    value
        .as_str()
        .is_some_and(|text| !text.trim_matches([' ', '\t', '\r', '\n']).is_empty())
}

fn choice(value: &Value, allowed: &[&str]) -> bool {
    value.as_str().is_some_and(|text| allowed.contains(&text))
}

fn natural(value: &Value, minimum: u64, maximum: u64) -> bool {
    value
        .as_u64()
        .is_some_and(|number| minimum <= number && number <= maximum)
}

fn texts(value: &Value, minimum: usize) -> bool {
    value
        .as_array()
        .is_some_and(|values| values.len() >= minimum && values.iter().all(nonempty_text))
}

#[cfg(test)]
mod tests;
