mod generated;
pub mod relations;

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
    Design,
}

impl Profile {
    fn check(self, metadata: Option<&Value>, body: &str) -> Vec<Violation> {
        match self {
            Self::Metadata => generated::check_metadata(metadata),
            Self::Adr => generated::check_adr(metadata),
            Self::Design => generated::check_metadata(metadata)
                .into_iter()
                .chain(
                    crate::issues::note_errors(metadata, body)
                        .iter()
                        .map(|message| Violation::new("design.admission", message)),
                )
                .collect(),
        }
    }
}

pub fn check_paths(paths: &[PathBuf], profile: Profile) -> io::Result<Vec<Report>> {
    let mut reports = Vec::new();
    for path in select(paths)? {
        let markdown = fs::read_to_string(&path)?;
        let errors = match crate::frontmatter::parse::<Value>(&markdown) {
            Err(message) => vec![Violation::new(
                "document.frontmatter",
                &format!("{message} See docs/Documentation.md#metadata-and-links."),
            )],
            Ok((metadata, body)) => profile.check(metadata.as_ref(), body),
        };
        reports.push(Report { path, errors });
    }
    Ok(reports)
}

fn select(paths: &[PathBuf]) -> io::Result<BTreeSet<PathBuf>> {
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
    Ok(files)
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

pub const USAGE: &str = "usage: ac docs check [--profile metadata|adr|design] [--json] [FILE_OR_DIRECTORY ...]\n       ac docs template design\n       ac docs graph [--json] [FILE_OR_DIRECTORY ...]\n       ac docs rules";

pub const HELP: &str =
    "Check document contracts and inspect declared relations without changing files.

  check                Validate optional metadata, required ADR metadata or design notes.
  template             Print a design note to fill in, generated with its check.
  graph                Check both relation forms and report declarations and derived relations.
  rules                Print the contract and vocabulary generated from Lean.

  --profile metadata   Check YAML mappings when present (default; paths default to docs).
  --profile adr        Add required decision state and evidence (paths default to docs/adr).
  --profile design     Add design admission for notes whose frontmatter says
                       profile: design; other notes pass (paths default to docs/design).
  --json               Print per-file diagnostics as JSON.

Directories are searched recursively for .md files; nested hidden entries and symlinks
are skipped. Explicit files are accepted and repeated paths are checked once.
Use awiki for Markdown formatting, structure and link checks.
Graph inputs default to docs. Only explicit typed relations enter the graph;
JSON records declaration locations and the declaration IDs supporting each inference.
Invalid graphs report errors and withhold derived relations. Target revisions remain
distinct from current documents; this command does not fetch historical content.

Exit status: 0 valid, 1 invalid documents, 2 unavailable input or invalid arguments.";

pub fn run(args: &[String]) -> Result<bool, String> {
    let values: Vec<_> = args.iter().map(String::as_str).collect();
    if matches!(
        values.as_slice(),
        ["--help" | "-h"] | ["check" | "graph" | "rules" | "template", "--help" | "-h"]
    ) {
        println!("{USAGE}\n\n{HELP}");
        return Ok(true);
    }
    if values == ["rules"] {
        print!("{}", generated::RULES);
        return Ok(true);
    }
    if values == ["template", "design"] {
        print!("{}", crate::issues::note_template());
        return Ok(true);
    }
    let Some((action @ ("check" | "graph"), rest)) =
        values.split_first().map(|(first, rest)| (*first, rest))
    else {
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
                if action != "check" {
                    return Err("--profile applies only to docs check".into());
                }
                profile = match args.next() {
                    Some("metadata") => Profile::Metadata,
                    Some("adr") => Profile::Adr,
                    Some("design") => Profile::Design,
                    _ => {
                        return Err(format!(
                            "--profile requires metadata, adr or design\n{USAGE}"
                        ));
                    }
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
            Profile::Design => "docs/design",
        }));
    }
    if action == "graph" {
        let graph = relations::build(&paths).map_err(|error| error.to_string())?;
        let valid = graph.errors.is_empty();
        if json {
            println!(
                "{}",
                serde_json::to_string_pretty(&graph).map_err(|error| error.to_string())?
            );
        } else {
            for error in &graph.errors {
                println!(
                    "{}:{} [{}] {}",
                    error.origin.path.display(),
                    error.origin.line,
                    error.violation.rule,
                    error.violation.message
                );
            }
            if valid {
                println!(
                    "{} declarations, {} derived relations",
                    graph.declarations.len(),
                    graph.derived.len()
                );
            }
        }
        return Ok(valid);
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

fn known_keys(value: &Value, allowed: &[&str]) -> bool {
    value
        .as_object()
        .is_some_and(|object| object.keys().all(|key| allowed.contains(&key.as_str())))
}

#[cfg(test)]
mod tests;
