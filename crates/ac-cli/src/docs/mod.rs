mod generated;

use serde::Serialize;
use serde_json::Value;
use std::{
    collections::BTreeSet,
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

#[derive(Clone, Copy)]
pub enum Profile {
    Metadata,
    Adr,
}

impl Profile {
    fn check(self, metadata: Option<&Value>) -> Vec<Violation> {
        match self {
            Self::Metadata => generated::check_metadata(metadata),
            Self::Adr => generated::check_adr(metadata),
        }
    }
}

pub fn check_paths(paths: &[PathBuf], profile: Profile) -> io::Result<Vec<Report>> {
    let mut files = BTreeSet::new();
    for path in paths {
        collect(path, &mut files)?;
    }
    if files.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "no Markdown documents selected; provide a .md file or a directory containing Markdown",
        ));
    }
    let mut reports = Vec::new();
    for path in files {
        let markdown = fs::read_to_string(&path)?;
        let errors = match crate::frontmatter::parse::<Value>(&markdown) {
            Err(message) => vec![Violation::new(
                "document.frontmatter",
                &format!("{message} See docs/Documentation.md#metadata-and-links."),
            )],
            Ok((metadata, _)) => profile.check(metadata.as_ref()),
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
            if !entry.file_type()?.is_symlink()
                && !entry.file_name().as_encoded_bytes().starts_with(b".")
            {
                collect(&entry.path(), files)?;
            }
        }
    } else if metadata.is_file() && path.extension().is_some_and(|value| value == "md") {
        files.insert(path.canonicalize()?);
    }
    Ok(())
}

pub const USAGE: &str =
    "usage: ac docs check [--profile metadata|adr] [--json] [FILE_OR_DIRECTORY ...]";

pub const HELP: &str = "Validate optional metadata or required ADR metadata without changing files.

  --profile metadata   Check YAML mappings when present (default; paths default to docs).
  --profile adr        Add required decision state and evidence (paths default to docs/adr).
  --json               Print per-file diagnostics as JSON.

Directories are searched recursively for .md files; nested hidden entries and symlinks
are skipped. Explicit files are accepted and repeated paths are checked once.
Use awiki for Markdown formatting, structure and link checks.

Exit status: 0 valid, 1 invalid documents, 2 unavailable input or invalid arguments.";

pub fn run(args: &[String]) -> Result<bool, String> {
    let values: Vec<_> = args.iter().map(String::as_str).collect();
    if matches!(
        values.as_slice(),
        ["--help" | "-h"] | ["check", "--help" | "-h"]
    ) {
        println!("{USAGE}\n\n{HELP}");
        return Ok(true);
    }
    let Some(("check", rest)) = values.split_first().map(|(first, rest)| (*first, rest)) else {
        return Err(USAGE.into());
    };
    let mut json = false;
    let mut profile = Profile::Metadata;
    let mut paths = Vec::new();
    let mut args = rest.iter().copied();
    while let Some(arg) = args.next() {
        match arg {
            "--json" => json = true,
            "--profile" => {
                profile = match args.next() {
                    Some("metadata") => Profile::Metadata,
                    Some("adr") => Profile::Adr,
                    _ => return Err(format!("--profile requires metadata or adr\n{USAGE}")),
                }
            }
            "--" => {
                paths.extend(args.map(PathBuf::from));
                break;
            }
            value if value.starts_with('-') => {
                return Err(format!("unknown option: {value}\n{USAGE}"));
            }
            value => paths.push(PathBuf::from(value)),
        }
    }
    if paths.is_empty() {
        paths.push(PathBuf::from(match profile {
            Profile::Metadata => "docs",
            Profile::Adr => "docs/adr",
        }));
    }
    let reports = check_paths(&paths, profile).map_err(|error| error.to_string())?;
    let valid = reports.iter().all(|report| report.errors.is_empty());
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&reports).map_err(|error| error.to_string())?
        );
    } else {
        for report in &reports {
            for error in &report.errors {
                println!(
                    "{} [{}] {}",
                    report.path.display(),
                    error.rule,
                    error.message
                );
            }
        }
        if valid {
            println!("{} documents passed", reports.len());
        }
    }
    Ok(valid)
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

fn texts(value: &Value, minimum: usize) -> bool {
    value
        .as_array()
        .is_some_and(|values| values.len() >= minimum && values.iter().all(nonempty_text))
}

#[cfg(test)]
mod tests;
