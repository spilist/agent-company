//! Reviewer inputs: parsed arguments, pinned subject, tree and critique-skill snapshot.
use super::super::Result;
use super::super::client;
use crate::{journal::store::validate_key, storage::digest};
use rusqlite::OptionalExtension;
use serde_json::{Value, json};
use std::{
    fs,
    io::Read as _,
    path::{Path, PathBuf},
    process::Command,
};

pub(super) const PROMPT_CAP: usize = 1024 * 1024;
pub(super) const SKILL_CAP: usize = 512 * 1024;

#[derive(Debug)]
pub(super) struct Args {
    pub store: PathBuf,
    pub endpoint: String,
    pub key: PathBuf,
    pub thread: String,
    pub prompt: PathBuf,
    pub agent: Option<String>,
    pub tree: PathBuf,
    pub seconds: u64,
    pub id: Option<String>,
    pub subject: String,
}

pub(super) fn now_ms() -> u64 {
    std::time::UNIX_EPOCH
        .elapsed()
        .unwrap_or_default()
        .as_millis() as u64
}

pub(super) fn parse_args(raw: &[String]) -> Result<Args> {
    let (mut tree, mut seconds, mut id, mut subject) = (None, None, None, None);
    let mut positional = Vec::new();
    let mut index = 0;
    while index < raw.len() {
        let arg = raw[index].as_str();
        index += 1;
        let mut take = |name: &str| -> Result<Option<String>> {
            if arg != name {
                return Ok(None);
            }
            let Some(value) = raw.get(index) else {
                return Err(format!("{name} needs a value").into());
            };
            index += 1;
            Ok(Some(value.clone()))
        };
        if let Some(value) = take("--tree")? {
            tree = Some(PathBuf::from(value));
            continue;
        }
        if let Some(value) = take("--seconds")? {
            seconds = Some(
                value
                    .parse::<u64>()
                    .map_err(|_| "--seconds must be an integer")?,
            );
            continue;
        }
        if let Some(value) = take("--id")? {
            id = Some(value);
            continue;
        }
        if let Some(value) = take("--subject")? {
            subject = Some(value);
            continue;
        }
        if arg.starts_with("--") {
            return Err(format!("Unknown reviewer option {arg}").into());
        }
        positional.push(arg.to_owned());
    }
    if !(5..=6).contains(&positional.len()) {
        return Err("usage: ac worker reviewer STORE ENDPOINT KEY THREAD PROMPT_FILE [AGENT[:MODEL]] --subject proposal:<id>:<digest>|commit:<oid> [--tree DIR] [--seconds N] [--id reviewer-ID]".into());
    }
    let seconds = seconds.unwrap_or(900);
    if !(1..=3600).contains(&seconds) {
        return Err("--seconds must be between 1 and 3600".into());
    }
    let thread = positional[3].clone();
    validate_key(&thread)?;
    if let Some(id) = &id {
        validate_key(id)?;
        if !id.starts_with("reviewer-") || id.len() > 100 {
            return Err("--id must begin with reviewer- and contain at most 100 characters".into());
        }
    }
    Ok(Args {
        store: positional[0].clone().into(),
        endpoint: positional[1].clone(),
        key: positional[2].clone().into(),
        thread,
        prompt: positional[4].clone().into(),
        agent: positional.get(5).cloned(),
        tree: tree.unwrap_or(std::env::current_dir()?),
        seconds,
        id,
        subject: subject.ok_or("--subject is required (proposal:<id>:<digest> or commit:<oid>)")?,
    })
}

pub(super) fn read_bounded(path: &Path, cap: usize, label: &str) -> Result<Vec<u8>> {
    let mut file = storage_open(path, label)?;
    let mut bytes = Vec::new();
    (&mut file).take((cap + 1) as u64).read_to_end(&mut bytes)?;
    if bytes.len() > cap {
        return Err(format!("{label}이 {cap}바이트 한도를 넘음").into());
    }
    Ok(bytes)
}

fn storage_open(path: &Path, label: &str) -> Result<fs::File> {
    crate::storage::open_regular(path, false)
        .map_err(|error| format!("{label}을 읽을 수 없음: {error}").into())
}

fn git(tree: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new("git")
        .arg("-C")
        .arg(tree)
        .args(args)
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "git {} 실패: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    Ok(output.stdout)
}

pub(super) fn tree_state(tree: &Path) -> Result<(String, String)> {
    let head = String::from_utf8(git(tree, &["rev-parse", "--verify", "HEAD^{commit}"])?)?
        .trim()
        .to_owned();
    if !is_oid(&head) {
        return Err("작업 트리의 전체 commit ID를 읽을 수 없음".into());
    }
    let status = git(tree, &["status", "--porcelain"])?;
    if !status.is_empty() {
        return Err("작업 트리가 깨끗하지 않음: 검토 전에 변경을 커밋하세요".into());
    }
    let ignored = git(tree, &["status", "--porcelain", "--ignored", "-z"])?;
    Ok((head, digest(&ignored)))
}

pub(super) fn is_oid(value: &str) -> bool {
    matches!(value.len(), 40 | 64)
        && value
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn hex64(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn proposal_document(args: &Args, id: &str) -> Result<Value> {
    let journal = args.store.join("journal.sqlite3");
    if journal.exists() {
        let db = crate::storage::read_database(&journal)?;
        let doc: Option<String> = db
            .query_row(
                "SELECT document FROM workspace_proposals WHERE id=?1",
                [id],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten();
        if let Some(doc) = doc {
            return Ok(serde_json::from_str(&doc)?);
        }
    }
    let view = client::call(&args.endpoint, &args.key, "state", None)?;
    view["wiki"]["proposals"]
        .as_array()
        .and_then(|list| list.iter().find(|p| p["id"] == id))
        .cloned()
        .ok_or_else(|| format!("제안 {id}을 찾을 수 없음").into())
}

pub(super) type Subject = (String, Option<Value>, Option<String>);

pub(super) fn verify_subject(args: &Args, tree: &Path, head: &str) -> Result<Subject> {
    if let Some(rest) = args.subject.strip_prefix("commit:") {
        if !is_oid(rest) {
            return Err("--subject commit must be a full lowercase Git object ID".into());
        }
        if head != rest {
            return Err("--subject commit이 작업 트리 HEAD와 다름".into());
        }
        git(tree, &["cat-file", "-e", &format!("{rest}^{{commit}}")])?;
        return Ok((args.subject.clone(), None, None));
    }
    let Some(rest) = args.subject.strip_prefix("proposal:") else {
        return Err("--subject must be proposal:<id>:<digest> or commit:<oid>".into());
    };
    let Some((id, expected)) = rest.split_once(':') else {
        return Err("--subject proposal needs <id>:<digest>".into());
    };
    validate_key(id)?;
    if !hex64(expected) {
        return Err("--subject proposal digest must be 64 lowercase hex".into());
    }
    let doc = proposal_document(args, id)?;
    let doc_thread = doc
        .get("thread")
        .filter(|value| !value.is_null())
        .or_else(|| doc.get("task"))
        .and_then(Value::as_str);
    if doc["id"] != id || doc_thread != Some(args.thread.as_str()) {
        return Err("제안 id/thread가 --subject 및 THREAD와 다름".into());
    }
    let content = doc["content"]
        .as_str()
        .filter(|text| !text.trim().is_empty())
        .ok_or("제안 원문이 비어 있음")?
        .to_owned();
    let actual = digest(content.as_bytes());
    if doc["digest"] != expected || actual != expected {
        return Err("제안 원문 digest가 --subject와 다름".into());
    }
    let info = json!({"id":id,"digest":expected,"basis":doc["basis"]});
    Ok((args.subject.clone(), Some(info), Some(content)))
}

pub(super) type SkillFiles = Vec<(String, Vec<u8>)>;

pub(super) fn skill_snapshot(tree: &Path) -> Result<(SkillFiles, String)> {
    let dir = tree.join(".agents/skills/critique");
    let skill = read_bounded(&dir.join("SKILL.md"), SKILL_CAP, "critique 스킬")?;
    if String::from_utf8_lossy(&skill).trim().is_empty() {
        return Err("critique 스킬이 비어 있음".into());
    }
    let mut files = vec![("SKILL.md".to_owned(), skill)];
    let references = dir.join("references");
    if references.is_dir() {
        let mut names = Vec::new();
        for entry in fs::read_dir(&references)? {
            let entry = entry?;
            if fs::symlink_metadata(entry.path())?.is_file() {
                names.push(entry.file_name().to_string_lossy().to_string());
            }
        }
        names.sort();
        for name in names {
            let bytes = read_bounded(&references.join(&name), SKILL_CAP, "critique 참고 문헌")?;
            files.push((format!("references/{name}"), bytes));
        }
    }
    let total: usize = files
        .iter()
        .map(|(name, bytes)| name.len() + bytes.len())
        .sum();
    if total > SKILL_CAP {
        return Err("critique 스킬 사본이 512KiB 한도를 넘음".into());
    }
    let mut combined = Vec::new();
    for (name, bytes) in &files {
        combined.extend_from_slice(name.as_bytes());
        combined.push(0);
        combined.extend_from_slice(&bytes.len().to_le_bytes());
        combined.extend_from_slice(bytes);
    }
    Ok((files, digest(&combined)))
}

pub(super) fn effective_prompt(
    files: &[(String, Vec<u8>)],
    prompt: &str,
    proposal: Option<&str>,
) -> Result<String> {
    let mut text = String::new();
    for (name, bytes) in files {
        let body = String::from_utf8(bytes.clone())
            .map_err(|_| format!("critique 파일 {name}이 UTF-8이 아님"))?;
        text.push_str(&format!("<!-- critique snapshot: {name} -->\n{body}\n\n"));
    }
    text.push_str("<!-- review request -->\n");
    text.push_str(prompt);
    if let Some(content) = proposal {
        text.push_str("\n\n<!-- subject proposal (stored immutable content) -->\n");
        text.push_str(content);
    }
    if text.len() > 2 * 1024 * 1024 {
        return Err("검토자 프롬프트가 2MiB 한도를 넘음".into());
    }
    Ok(text)
}
