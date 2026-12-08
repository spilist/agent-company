mod generated;
mod github;
mod markdown;
mod writes;

use crate::storage::digest as hash;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{fs, path::Path};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    key: String,
    title: String,
    #[serde(default)]
    labels: Vec<String>,
    #[serde(default)]
    expected: Option<String>,
    #[serde(skip)]
    body: String,
}

#[derive(Debug, Serialize)]
pub struct Facts {
    title: bool,
    summary: bool,
    design: bool,
    #[serde(rename = "existingPractice")]
    existing_practice: bool,
    proposal: bool,
    alternatives: usize,
    #[serde(rename = "comparisonEvidence")]
    comparison_evidence: bool,
    #[serde(rename = "smallerAlternative")]
    smaller_alternative: bool,
    #[serde(rename = "noRules")]
    no_rules: bool,
    #[serde(rename = "ruleRows")]
    rule_rows: Vec<RuleRow>,
    recommendation: bool,
    acceptance: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct RuleRow {
    rule: bool,
    home: String,
    reason: bool,
    test: bool,
}

fn draft_facts(draft: &Draft) -> Result<Facts> {
    markdown::facts(
        !draft.title.trim().is_empty(),
        draft
            .labels
            .iter()
            .any(|label| label.eq_ignore_ascii_case("design")),
        &draft.body,
    )
}

pub fn note_template() -> &'static str {
    generated::NOTE_TEMPLATE
}

pub const NOTE_BASELINE: &str = generated::NOTE_BASELINE;

pub fn note_errors(listed: bool, note: Option<(Option<&Value>, &str)>) -> Vec<String> {
    let (key, value) = generated::NOTE_MARKER;
    let (metadata, body) = note.unwrap_or_default();
    let marked = metadata.and_then(|data| data.get(key)?.as_str()) == Some(value);
    match markdown::facts(true, marked, if marked { body } else { "" }) {
        Ok(facts) => generated::check_note(note.is_some(), listed, &facts)
            .into_iter()
            .map(String::from)
            .collect(),
        Err(error) => vec![error.to_string()],
    }
}

fn read_draft(path: &Path) -> Result<Draft> {
    let content = fs::read_to_string(path)?;
    let (metadata, body) = crate::frontmatter::parse(&content)?;
    let mut draft: Draft = metadata
        .ok_or("draft must begin with YAML frontmatter; run ac issues template work or design")?;
    if draft.key.is_empty()
        || draft.key.len() > 128
        || !draft
            .key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    {
        return Err("key must contain 1 to 128 ASCII letters, digits, dots, underscores, or hyphens; reuse it when recovering the same write".into());
    }
    if draft
        .labels
        .iter()
        .any(|s| s.trim().is_empty() || s.trim() != s)
    {
        return Err("labels must contain nonblank names without surrounding whitespace".into());
    }
    draft.labels = draft
        .labels
        .into_iter()
        .map(|label| label.to_lowercase())
        .collect();
    draft.labels.sort_by_key(|s| s.to_lowercase());
    if draft
        .labels
        .windows(2)
        .any(|pair| pair[0].eq_ignore_ascii_case(&pair[1]))
    {
        return Err("labels must be distinct".into());
    }
    draft.body = body.trim().into();
    Ok(draft)
}

fn payload(draft: &Draft) -> Value {
    json!({"title":draft.title, "labels":draft.labels, "body":format!("{}\n\n<!-- ac-write:{} -->", draft.body, hash(draft.key.as_bytes()))})
}

pub const USAGE: &str = "usage: ac issues template work|design\n       ac issues check DRAFT\n       ac issues create STORE OWNER/REPO DRAFT\n       ac issues inspect OWNER/REPO NUMBER\n       ac issues update STORE OWNER/REPO NUMBER DRAFT\n       ac issues reconcile STORE OWNER/REPO KEY NUMBER";

const HELP: &str = "Validate issue drafts and retain the intent and receipt of GitHub writes.

  template    Print a Markdown draft with YAML key, title and labels.
  check       Print draft violations as JSON without writing to GitHub.
  create      Validate and create an issue using the installed, authenticated gh CLI.
  inspect     Read an issue and the expected fingerprint needed for an update.
  update      Replace the desired title, labels and body; set expected in the draft first.
  reconcile   Recover an uncertain write by checking an exact matching GitHub issue.

STORE is a persistent directory outside the checkout; DRAFT is a local Markdown file.
Use an explicit OWNER/REPO and a unique key for each intended write. Reuse that key
with identical content when recovering the same write; completed writes replay their
saved receipt. An uncertain attempt blocks automatic retries until reconciled.
Read before updating: a changed fingerprint is rejected. External GitHub writers
can still race after inspection; the adapter does not provide a GitHub-wide lock.

Exit status: 0 success, 1 rejected check, 2 invalid input or an operation error.";

pub fn run(args: &[String]) -> Result<bool> {
    let values: Vec<_> = args.iter().map(String::as_str).collect();
    match values.as_slice() {
        ["--help" | "-h"]
        | [
            "template" | "check" | "create" | "inspect" | "update" | "reconcile",
            "--help" | "-h",
        ] => println!("{USAGE}\n\n{HELP}"),
        ["template", kind @ ("work" | "design")] => {
            let template = if *kind == "design" {
                include_str!("../../../../.github/ISSUE_TEMPLATE/Design.md")
            } else {
                include_str!("../../../../.github/ISSUE_TEMPLATE/Work.md")
            };
            let body = template
                .strip_prefix("---\n")
                .and_then(|s| s.split_once("\n---\n"))
                .ok_or("invalid embedded issue template")?
                .1;
            println!(
                "---\nkey: replace-with-a-unique-write-key\ntitle: \"\"\nlabels: {}\n---\n{}",
                if *kind == "design" { "[design]" } else { "[]" },
                body.trim()
            );
        }
        ["check", path] => {
            let errors = generated::check(&draft_facts(&read_draft(Path::new(path))?)?);
            println!("{}", serde_json::to_string_pretty(&errors)?);
            return Ok(errors.is_empty());
        }
        ["inspect", repo, number] => {
            let issue = github::read(repo, number)?;
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &json!({"expected": github::fingerprint(&issue)?, "issue": issue})
                )?
            );
        }
        ["create", store, repo, path] => submit(store, repo, None, path)?,
        ["update", store, repo, number, path] => submit(store, repo, Some(number), path)?,
        ["reconcile", store, repo, key, number] => {
            let result = writes::reconcile(Path::new(store), repo, key, number)?;
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        _ => return Err(USAGE.into()),
    }
    Ok(true)
}

fn submit(store: &str, repo: &str, number: Option<&str>, path: &str) -> Result<()> {
    let draft = read_draft(Path::new(path))?;
    let errors = generated::check(&draft_facts(&draft)?);
    if !errors.is_empty() {
        return Err(errors.join("\n").into());
    }
    let result = writes::submit(Path::new(store), repo, number, &draft)?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}

#[cfg(test)]
mod model_tests;

#[cfg(test)]
mod tests;
