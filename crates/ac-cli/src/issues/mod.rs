mod generated;
mod markdown;

use serde::Deserialize;
use serde_json::Value;
use std::{fs, path::Path};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    key: String,
    title: String,
    #[serde(default)]
    labels: Vec<String>,
    #[serde(skip)]
    body: String,
}

fn draft_facts(draft: &Draft) -> Result<generated::Facts> {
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
        Ok(facts) => generated::check_note(note.is_some(), listed, &facts),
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
        return Err("key must contain 1 to 128 ASCII letters, digits, dots, underscores, or hyphens; use it in the draft".into());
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

pub const USAGE: &str = "usage: ac issues template work|design\n       ac issues check DRAFT";

const HELP: &str = "Validate issue drafts before they are written to GitHub.

  template    Print a Markdown draft with YAML key, title and labels.
  check       Print draft violations as JSON without writing to GitHub.

DRAFT is a local Markdown file.

Exit status: 0 success, 1 rejected check, 2 invalid input or an operation error.";

pub fn run(args: &[String]) -> Result<bool> {
    let values: Vec<_> = args.iter().map(String::as_str).collect();
    match values.as_slice() {
        ["--help" | "-h"] | ["template" | "check", "--help" | "-h"] => {
            println!("{USAGE}\n\n{HELP}")
        }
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
        _ => return Err(USAGE.into()),
    }
    Ok(true)
}

#[test]
fn every_translated_rule_matches_its_lean_definition_on_every_sample() {
    crate::test_lean::compare("issues", &[("issues", generated::rule)]);
}

#[cfg(test)]
mod tests;
