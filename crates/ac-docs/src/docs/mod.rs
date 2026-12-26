mod notices;
pub mod public;
mod sources;
mod styles;
pub(crate) use generated::{mutation_failed, mutation_succeeded, publish_mutation};
mod comments;
mod generated;
mod length;
mod outputs_generated;
pub mod relations;

use serde::Serialize;
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

const ADR_DIR: &str = "docs/adr";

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
    Files,
}

impl Profile {
    fn check(self, metadata: Option<&Value>) -> Vec<Violation> {
        match self {
            Self::Metadata | Self::Design => generated::check_metadata(metadata),
            Self::Adr => generated::check_adr(metadata),
            Self::Files => generated::check_files(metadata),
        }
    }
}

pub fn check_paths(paths: &[PathBuf], profile: Profile) -> io::Result<Vec<Report>> {
    let mut reports = Vec::new();
    let every = matches!(profile, Profile::Files);
    for path in select(paths, every)? {
        let errors = if every {
            let name = path.file_name().map(|name| name.to_string_lossy());
            profile.check(Some(&serde_json::json!({
                "name": name,
                "bytes": fs::metadata(&path)?.len(),
            })))
        } else {
            match crate::frontmatter::parse::<Value>(&fs::read_to_string(&path)?) {
                Err(message) => vec![frontmatter_violation(&message)],
                Ok((metadata, _)) => profile.check(metadata.as_ref()),
            }
        };
        reports.push(Report { path, errors });
    }
    Ok(reports)
}

fn frontmatter_violation(message: &str) -> Violation {
    Violation::new(
        "document.frontmatter",
        &format!("{message} See docs/Documentation.md#metadata-and-links."),
    )
}

pub fn check_designs(paths: &[PathBuf]) -> io::Result<Vec<Report>> {
    let mut reports = Vec::new();
    for path in paths {
        let directory = fs::metadata(path)?.is_dir();
        let folder = if directory {
            path.as_path()
        } else {
            path.parent().unwrap_or(Path::new(""))
        };
        let listed: BTreeSet<String> =
            match fs::read_to_string(folder.join(crate::issues::NOTE_BASELINE)) {
                Ok(text) => text.lines().map(|line| line.trim().to_owned()).collect(),
                Err(error) if error.kind() == io::ErrorKind::NotFound => BTreeSet::new(),
                Err(error) => return Err(error),
            };
        let mut names = BTreeSet::new();
        if directory {
            for entry in fs::read_dir(path)? {
                let entry = entry?;
                let name = entry.file_name().to_string_lossy().into_owned();
                if entry.file_type()?.is_file() && name.ends_with(".md") && !name.starts_with('.') {
                    names.insert(name);
                }
            }
            names.extend(listed.iter().filter(|name| !name.is_empty()).cloned());
        } else if let Some(name) = path.file_name() {
            names.insert(name.to_string_lossy().into_owned());
        }
        for name in names {
            let file = folder.join(&name);
            let source = match fs::read_to_string(&file) {
                Ok(source) => Some(source),
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => return Err(error),
            };
            let parsed = source
                .as_deref()
                .map(crate::frontmatter::parse::<Value>)
                .transpose();
            let errors = match &parsed {
                Err(message) => vec![frontmatter_violation(message)],
                Ok(note) => Profile::Design
                    .check(note.as_ref().and_then(|(metadata, _)| metadata.as_ref()))
                    .into_iter()
                    .chain(
                        crate::issues::note_errors(
                            listed.contains(&name),
                            note.as_ref()
                                .map(|(metadata, body)| (metadata.as_ref(), *body)),
                        )
                        .iter()
                        .map(|message| Violation::new("design.admission", message)),
                    )
                    .collect(),
            };
            reports.push(Report { path: file, errors });
        }
    }
    if reports.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "no design notes selected; provide a .md file or a directory with Markdown directly in it",
        ));
    }
    Ok(reports)
}

fn select(paths: &[PathBuf], every: bool) -> io::Result<BTreeSet<PathBuf>> {
    let mut files = BTreeSet::new();
    for path in paths {
        collect(path, every, &mut files)?;
    }
    if files.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "no documents selected; provide a file or a directory containing the checked kind",
        ));
    }
    Ok(files)
}

fn collect(path: &Path, every: bool, files: &mut BTreeSet<PathBuf>) -> io::Result<()> {
    let metadata = fs::metadata(path)?;
    if metadata.is_dir() {
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            if !entry.file_type()?.is_symlink()
                && !entry.file_name().as_encoded_bytes().starts_with(b".")
            {
                collect(&entry.path(), every, files)?;
            }
        }
    } else if metadata.is_file() && (every || path.extension().is_some_and(|value| value == "md")) {
        files.insert(path.canonicalize()?);
    }
    Ok(())
}

pub const USAGE: &str = "usage: ac docs check [--profile metadata|adr|design|files] [--json] [FILE_OR_DIRECTORY ...]\n       ac docs template design\n       ac docs graph [--json] [FILE_OR_DIRECTORY ...]\n       ac docs rules\n       ac docs sources\n       ac docs styles\n       ac docs notices [--list] [DIR]\n       ac docs public COMMIT";

pub const HELP: &str =
    "Check document contracts and inspect declared relations without changing files.

  check                Validate optional metadata, required ADR metadata or design notes.
  sources              Check source growth and public exposure against Git history.
  styles               Check Svelte style measurements from standard input.
  notices              Check the Svelte notice catalog and render sites in DIR (default src or web/src).
  public COMMIT        Check outgoing history from origin/main to a full commit ID.
  template             Print a design note to fill in, generated with its check.
  graph                Check both relation forms and report declarations and derived relations.
  rules                Print the contract and vocabulary generated from Lean.

  --profile metadata   Check YAML mappings when present (default; paths default to docs).
  --profile adr        Add required decision state and evidence (paths default to docs/adr).
  --profile design     Check the notes directly in a directory (default docs/design):
                       each carries profile: design frontmatter and passes design
                       admission, or is named in that directory's design-baseline.txt,
                       whose entries must still exist unmarked.
  --profile files      Refuse archives and oversized files of any kind (paths default to docs).
  --lengths            With the files profile, check source lengths and print totals.
  --comments           With --lengths, list every file that still holds comment lines as path<TAB>kind<TAB>count.
  --base REV           With --lengths, compare lengths against base revision REV
                       (default: merge-base of HEAD and origin/main, else HEAD).
  --json               Print per-file diagnostics as JSON.

Directories are searched recursively for .md files; nested hidden entries and symlinks
are skipped. Explicit files are accepted and repeated paths are checked once.
Use awiki for Markdown formatting, structure and link checks.
Graph inputs default to docs. Only explicit typed relations enter the graph;
JSON records declaration locations and the declaration IDs supporting each inference.
Invalid graphs report errors and withhold derived relations. Target revisions remain
distinct from current documents; this command does not fetch historical content.

Exit status: 0 valid, 1 invalid documents, 2 unavailable input or invalid arguments.";

pub fn run(args: &[String], node: fn() -> Command) -> Result<bool, String> {
    let values: Vec<_> = args.iter().map(String::as_str).collect();
    if matches!(
        values.as_slice(),
        ["--help" | "-h"]
            | [
                "check" | "graph" | "rules" | "template" | "notices",
                "--help" | "-h"
            ]
    ) {
        println!("{USAGE}\n\n{HELP}");
        return Ok(true);
    }
    if let ["public", tip] = values.as_slice() {
        return public::push(Path::new("."), tip).map_err(|e| e.to_string());
    }
    if let ["pre-push", _, _, _] = values.as_slice() {
        return public::hook().map_err(|e| e.to_string());
    }
    if values == ["styles"] {
        return styles::check().map_err(|e| e.to_string());
    }
    if values.first() == Some(&"notices") {
        return notices::run(&args[1..]);
    }
    if values == ["sources"] {
        return sources::check().map_err(|e| e.to_string());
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
    let mut lengths = false;
    let mut comments = false;
    let mut base: Option<String> = None;
    let mut profile = Profile::Metadata;
    let mut paths = Vec::new();
    let mut args = rest.iter().copied();
    while let Some(arg) = args.next() {
        match arg {
            "--json" => json = true,
            "--lengths" => lengths = true,
            "--comments" => comments = true,
            "--base" => {
                let Some(rev) = args.next() else {
                    return Err(format!("--base requires a revision\n{USAGE}"));
                };
                base = Some(rev.to_owned());
            }
            "--profile" => {
                if action != "check" {
                    return Err("--profile applies only to docs check".into());
                }
                profile = match args.next() {
                    Some("metadata") => Profile::Metadata,
                    Some("adr") => Profile::Adr,
                    Some("design") => Profile::Design,
                    Some("files") => Profile::Files,
                    _ => {
                        return Err(format!(
                            "--profile requires metadata, adr, design or files\n{USAGE}"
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
            Profile::Metadata | Profile::Files => "docs",
            Profile::Adr => ADR_DIR,
            Profile::Design => "docs/design",
        }));
    }
    if comments && (!lengths || !matches!(profile, Profile::Files) || json || action != "check") {
        return Err("--comments requires --lengths with the files profile without --json".into());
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
    if lengths && (!matches!(profile, Profile::Files) || json || action != "check") {
        return Err("--lengths requires the files profile without --json".into());
    }
    if base.is_some()
        && (!lengths || !matches!(profile, Profile::Files) || json || action != "check")
    {
        return Err("--base requires --lengths with the files profile without --json".into());
    }
    let mut reports = match profile {
        Profile::Design => check_designs(&paths),
        _ => check_paths(&paths, profile),
    }
    .map_err(|error| error.to_string())?;
    if lengths {
        reports.extend(
            length::check(Path::new("."), base.as_deref(), comments, node)
                .map_err(|error| error.to_string())?,
        );
    }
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

fn suffix_free(value: &Value, suffixes: &[&str]) -> bool {
    value.as_str().is_some_and(|name| {
        let name = name.to_ascii_lowercase();
        !suffixes.iter().any(|suffix| name.ends_with(suffix))
    })
}

fn at_most(value: &Value, limit: u64) -> bool {
    value.as_u64().is_some_and(|size| size <= limit)
}

fn known_keys(value: &Value, allowed: &[&str]) -> bool {
    value
        .as_object()
        .is_some_and(|object| object.keys().all(|key| allowed.contains(&key.as_str())))
}

#[cfg(test)]
#[path = "../../../../tools/xtask/generated.rs"]
mod build_rules;

#[test]
fn every_translated_rule_matches_its_lean_definition_on_every_sample() {
    crate::test_lean::compare(
        "docs",
        &[("docs", generated::rule), ("build", build_rules::rule)],
    );
}

#[cfg(test)]
mod model_tests;

#[cfg(test)]
mod tests;
