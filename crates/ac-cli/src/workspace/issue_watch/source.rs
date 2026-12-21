use crate::storage;
use crate::workspace::{Result, landing::github::GitHub, repositories};
use rusqlite::Connection;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

const MAX_COMMENT_PAGES: u32 = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IssueRef {
    pub repository: String,
    pub number: u64,
}

pub(crate) fn parse_issue_url(url: &str) -> Result<IssueRef> {
    let rest = url
        .strip_prefix("https://github.com/")
        .ok_or("GitHub issue link must be https://github.com/OWNER/REPO/issues/NUMBER")?;
    let mut parts = rest.split('/');
    let (Some(owner), Some(repo), Some("issues"), Some(number), None) = (
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
    ) else {
        return Err("GitHub issue link must be https://github.com/OWNER/REPO/issues/NUMBER".into());
    };
    let valid = |value: &str| {
        !value.is_empty()
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    };
    if !valid(owner) || !valid(repo) {
        return Err("GitHub issue link has an invalid repository".into());
    }
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return Err("GitHub issue link number must be a positive integer".into());
    }
    let parsed: u64 = number.parse()?;
    if parsed == 0 || parsed.to_string() != number {
        return Err(
            "GitHub issue link number must be a positive integer without leading zeroes".into(),
        );
    }
    Ok(IssueRef {
        repository: format!(
            "{}/{}",
            owner.to_ascii_lowercase(),
            repo.to_ascii_lowercase()
        ),
        number: parsed,
    })
}

pub(crate) fn canonical_issue_url(reference: &IssueRef) -> String {
    format!(
        "https://github.com/{}/issues/{}",
        reference.repository, reference.number
    )
}

pub(crate) fn gh_path() -> PathBuf {
    std::env::var_os("AC_ISSUE_GH")
        .filter(|value| !value.is_empty())
        .or_else(|| std::env::var_os("AC_LANDING_GITHUB_GH").filter(|value| !value.is_empty()))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("gh"))
}

fn registered(db: &Connection, repository: &str) -> Result<()> {
    let wanted = repository.to_ascii_lowercase();
    let matches = repositories::all(db)?.into_iter().any(|item| {
        item.remote.as_deref().is_some_and(|remote| {
            let remote = remote.trim().trim_end_matches(".git");
            [
                format!("https://github.com/{wanted}"),
                format!("http://github.com/{wanted}"),
                format!("git{}github.com:{wanted}", '\u{40}'),
                format!("ssh://git{}github.com:{wanted}", '\u{40}'),
                format!("git://github.com/{wanted}"),
            ]
            .iter()
            .any(|candidate| remote.eq_ignore_ascii_case(candidate))
        })
    });
    if !matches {
        return Err(format!(
            "GitHub repository {repository} is not registered as a repository remote"
        )
        .into());
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub(crate) struct Comment {
    pub(crate) id: u64,
    pub(crate) version: String,
    pub(crate) author: String,
    pub(crate) updated_at: String,
    pub(crate) body: String,
    pub(crate) url: String,
}

#[derive(Debug, Clone)]
pub(crate) struct Baseline {
    pub reference: IssueRef,
    versions: BTreeMap<u64, String>,
    pub stop_reason: Option<String>,
}

fn version(updated_at: &str, body: &str) -> String {
    storage::digest(format!("{updated_at}\0{body}").as_bytes())
}

fn comment(repository: &str, number: u64, item: &Value) -> Result<Comment> {
    let id = item["id"]
        .as_u64()
        .filter(|id| *id > 0)
        .ok_or("GitHub issue comment has no valid id")?;
    let body = item["body"]
        .as_str()
        .ok_or("GitHub issue comment has no body")?;
    let author = item["user"]["login"]
        .as_str()
        .filter(|login| !login.is_empty())
        .ok_or("GitHub issue comment has no author")?;
    let updated_at = item["updated_at"]
        .as_str()
        .filter(|value| !value.is_empty())
        .ok_or("GitHub issue comment has no update time")?;
    let url = item["html_url"]
        .as_str()
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| {
            format!("https://github.com/{repository}/issues/{number}#issuecomment-{id}")
        });
    Ok(Comment {
        id,
        version: version(updated_at, body),
        author: author.to_owned(),
        updated_at: updated_at.to_owned(),
        body: body.to_owned(),
        url,
    })
}

fn issue_stop(issue: &Value) -> Result<Option<String>> {
    let state = issue["state"].as_str().ok_or("GitHub issue has no state")?;
    let closed_at = match &issue["closed_at"] {
        Value::String(value) if !value.is_empty() => true,
        Value::Null | Value::String(_) => false,
        _ => return Err("GitHub issue closed_at is invalid".into()),
    };
    Ok((state != "open" || closed_at).then(|| "issue_closed".to_owned()))
}

pub(crate) fn fetch(
    db: &Connection,
    gh: &Path,
    reference: &IssueRef,
) -> Result<(Option<String>, Vec<Comment>)> {
    registered(db, &reference.repository)?;
    let github = GitHub {
        repository: &reference.repository,
        executable: gh,
    };
    let issue = github.issue(reference.number)?;
    let stop = issue_stop(&issue)?;
    if stop.is_some() {
        return Ok((stop, Vec::new()));
    }
    let comments = github.issue_comments_to(reference.number, MAX_COMMENT_PAGES)?;
    let comments = comments
        .iter()
        .map(|item| comment(&reference.repository, reference.number, item))
        .collect::<Result<Vec<_>>>()?;
    Ok((stop, comments))
}

pub(crate) fn capture(db: &Connection, url: &str, gh: &Path) -> Result<Baseline> {
    let reference = parse_issue_url(url)?;
    let (stop_reason, comments) = fetch(db, gh, &reference)?;
    let versions = comments
        .into_iter()
        .map(|item| (item.id, item.version))
        .collect();
    Ok(Baseline {
        reference,
        versions,
        stop_reason,
    })
}

pub(crate) fn baseline_json(versions: &BTreeMap<u64, String>) -> Value {
    Value::Object(
        versions
            .iter()
            .map(|(id, version)| (id.to_string(), Value::String(version.clone())))
            .collect(),
    )
}

pub(crate) fn baseline_from_document(baseline: &Baseline) -> String {
    baseline_json(&baseline.versions).to_string()
}

pub(crate) fn parse_baseline(text: &str) -> Result<BTreeMap<u64, String>> {
    let value: Value = serde_json::from_str(text)?;
    let object = value
        .as_object()
        .ok_or("Issue watch baseline is not an object")?;
    let mut out = BTreeMap::new();
    for (key, value) in object {
        let id: u64 = key.parse()?;
        let version = value
            .as_str()
            .ok_or("Issue watch baseline version is invalid")?;
        out.insert(id, version.to_owned());
    }
    Ok(out)
}
