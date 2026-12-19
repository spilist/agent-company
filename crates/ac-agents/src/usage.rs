//! Locate registered sessions and their children, and expose only usage fields.
use crate::Result;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
};

/// Unix-millisecond spans `[start, end)` in which a session held a role; `None` is still open.
pub type Spans = Vec<(u64, Option<u64>)>;

/// Direct authority stays separate from the root of the provider's spawn chain.
#[derive(Default)]
pub struct Session {
    pub main: Spans,
    pub work: Spans,
    pub child: bool,
    pub starter: Option<String>,
    pub path: Option<PathBuf>,
}
pub type Sessions = BTreeMap<(String, String), Session>;

fn descendants(db: &Connection, sessions: &mut Sessions, cli: &str, sql: &str) -> Result<()> {
    let mut pending: Vec<_> = sessions
        .keys()
        .filter(|(c, _)| c == cli)
        .map(|(_, id)| id.clone())
        .collect();
    if pending.is_empty() {
        return Ok(());
    }
    let mut children = BTreeMap::<String, Vec<String>>::new();
    let mut parents = BTreeMap::<String, Option<String>>::new();
    let mut stmt = db.prepare(sql)?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let parent: String = row.get(0)?;
        let child: String = row.get(1)?;
        parents
            .entry(child.clone())
            .and_modify(|p| {
                if p.as_ref() != Some(&parent) {
                    *p = None;
                }
            })
            .or_insert(Some(parent.clone()));
        children.entry(parent).or_default().push(child);
    }
    // Finish discovery before resolving ownership. A registered intermediate
    // node can be visited before its own parent, in either provider.
    while let Some(id) = pending.pop() {
        if let Some(ids) = children.remove(&id) {
            for child in ids {
                sessions.entry((cli.to_owned(), child.clone())).or_default();
                pending.push(child);
            }
        }
    }
    for ((engine, id), session) in sessions {
        if engine != cli || !parents.contains_key(id) {
            continue;
        }
        session.child = true;
        let mut seen = BTreeSet::new();
        let mut at = id;
        while let Some(Some(parent)) = parents.get(at) {
            if !seen.insert(at) {
                break;
            }
            at = parent;
        }
        if !parents.contains_key(at) {
            session.starter = Some(at.clone());
        }
    }
    Ok(())
}

fn codex(sessions: &mut Sessions, home: &Path) -> Result<()> {
    let mut vars = crate::Vars::from([(std::ffi::OsString::from("HOME"), home.as_os_str().into())]);
    if let Some(path) = std::env::var_os("CODEX_HOME") {
        vars.insert("CODEX_HOME".into(), path);
    }
    let db = crate::codex_state(&vars)?;
    let edges = descendants(
        &db,
        sessions,
        "codex",
        "SELECT parent_thread_id,child_thread_id FROM thread_spawn_edges",
    );
    let mut paths = db.prepare("SELECT rollout_path FROM threads WHERE id=?")?;
    for ((cli, id), s) in sessions {
        if cli == "codex" {
            s.path = paths
                .query_row([id], |r| r.get::<_, String>(0))
                .optional()?
                .map(PathBuf::from);
        }
    }
    edges
}

fn claude(sessions: &mut Sessions, home: &Path) -> Result<()> {
    let dir = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".claude"));
    for project in fs::read_dir(dir.join("projects"))? {
        let project = project?;
        if !project.file_type()?.is_dir() {
            continue;
        }
        for entry in fs::read_dir(project.path())? {
            let path = entry?.path();
            if path.extension().is_none_or(|ext| ext != "jsonl") {
                continue;
            }
            let Some(id) = path.file_stem().and_then(|v| v.to_str()) else {
                continue;
            };
            let Some(s) = sessions.get_mut(&("claude".into(), id.into())) else {
                continue;
            };
            s.path = Some(path.clone());
            let folder = path.with_extension("").join("subagents");
            if !folder.is_dir() {
                continue;
            }
            for sub in fs::read_dir(folder)? {
                let file = sub?.path();
                if file.extension().is_some_and(|ext| ext == "jsonl") {
                    let key = format!(
                        "{id}/{}",
                        file.file_name().unwrap_or_default().to_string_lossy()
                    );
                    sessions.insert(
                        ("claude".into(), key),
                        Session {
                            starter: Some(id.to_owned()),
                            child: true,
                            path: Some(file),
                            ..Session::default()
                        },
                    );
                }
            }
        }
    }
    Ok(())
}

fn pi(sessions: &mut Sessions, home: &Path) -> Result<()> {
    let root = std::env::var_os("PI_CODING_AGENT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".pi/agent"))
        .join("sessions");
    let mut files = Vec::new();
    let mut folders = vec![root];
    while let Some(folder) = folders.pop() {
        let entries = match fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        for entry in entries {
            let path = entry?.path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|ext| ext == "jsonl") {
                files.push(path);
            }
        }
    }
    for path in files {
        let mut first = Vec::new();
        BufReader::new(fs::File::open(&path)?)
            .take(64 * 1024)
            .read_until(b'\n', &mut first)?;
        let Ok(header) = serde_json::from_slice::<Value>(&first) else {
            continue;
        };
        if header["type"] != "session" {
            continue;
        }
        let Some(id) = header["id"].as_str() else {
            continue;
        };
        if let Some(session) = sessions.get_mut(&("pi".into(), id.into())) {
            session.path = Some(path);
        }
    }
    Ok(())
}

pub struct Discovery {
    messages: Option<Connection>,
    complete: BTreeMap<&'static str, bool>,
}

impl Discovery {
    pub fn complete(&self, cli: &str) -> bool {
        self.complete.get(cli).copied().unwrap_or(false)
    }
    pub fn database(&self, cli: &str) -> Option<&Connection> {
        self.messages.as_ref().filter(|_| cli == "opencode")
    }
}

pub fn discover(sessions: &mut Sessions, home: &Path) -> Discovery {
    let codex_ok = codex(sessions, home).is_ok();
    let claude_ok = claude(sessions, home).is_ok();
    let pi_ok = pi(sessions, home).is_ok();
    let path = std::env::var_os("OPENCODE_DB")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share/opencode/opencode.db"));
    let open = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok();
    let open_ok = open.as_ref().is_some_and(|db| {
        descendants(
            db,
            sessions,
            "opencode",
            "SELECT parent_id,id FROM session WHERE parent_id IS NOT NULL",
        )
        .is_ok()
    });

    Discovery {
        messages: open,
        complete: BTreeMap::from([
            ("codex", codex_ok),
            ("claude", claude_ok),
            ("opencode", open_ok),
            ("pi", pi_ok),
        ]),
    }
}

fn label(v: &Value) -> String {
    v.as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 100
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-/:".contains(&b))
        })
        .unwrap_or("unknown")
        .to_owned()
}

pub type Counts = [Option<u64>; 4];

pub enum Record {
    Provider(String),
    Model(String),
    Cumulative(Counts),
    Message {
        key: String,
        model: String,
        provider: String,
        counts: Counts,
        gap: bool,
    },
    Messages {
        call: Option<String>,
        rows: Vec<(String, String, String, Counts)>,
        gap: bool,
    },
    SubagentStarted(String),
    Gap,
    Skip,
}

pub fn record(cli: &str, id: &str, v: &Value) -> Result<Record> {
    let p = &v["payload"];
    Ok(match (cli, v["type"].as_str()) {
        ("pi", Some("message")) if v["message"]["role"] == "assistant" => {
            let message = &v["message"];
            let usage = &message["usage"];
            let key = message["responseId"]
                .as_str()
                .filter(|key| !key.is_empty())
                .or_else(|| v["id"].as_str())
                .unwrap_or_default();
            if key.is_empty() || usage["input"].as_u64().is_none() {
                return Ok(Record::Gap);
            }
            let counts = ["input", "cacheRead", "cacheWrite", "output"].map(|k| usage[k].as_u64());
            Record::Message {
                key: key.into(),
                model: label(&message["model"]),
                provider: label(&message["provider"]),
                gap: counts.iter().any(Option::is_none),
                counts,
            }
        }
        ("pi", Some("message")) if v["message"]["role"] == "toolResult" => {
            let message = &v["message"];
            if message["toolName"] != "subagent" {
                return Ok(Record::Skip);
            }
            let Some(results) = message["details"]["results"].as_array() else {
                return Ok(Record::Gap);
            };
            let call = message["toolCallId"]
                .as_str()
                .or_else(|| v["id"].as_str())
                .unwrap_or_default();
            let call = (!call.is_empty()).then(|| call.to_owned());
            let mut messages = Vec::new();
            let mut gap = results.is_empty();
            for (index, result) in results.iter().enumerate() {
                let Some(model) = result["model"].as_str() else {
                    gap = true;
                    continue;
                };
                let Some(provider) = result["provider"].as_str() else {
                    gap = true;
                    continue;
                };
                let model = model.strip_prefix(&format!("{provider}/")).unwrap_or(model);
                let usage = &result["usage"];
                let counts =
                    ["input", "cacheRead", "cacheWrite", "output"].map(|key| usage[key].as_u64());
                if counts.iter().all(Option::is_none) || call.is_none() {
                    gap = true;
                    continue;
                }
                if counts.iter().any(Option::is_none) {
                    gap = true;
                }
                if result["status"].as_str() != Some("completed") {
                    gap = true;
                }
                let step = result["step"].as_u64().unwrap_or(index as u64);
                messages.push((
                    format!("{}:{step}:{index}", call.as_deref().unwrap_or_default()),
                    label(&Value::String(model.into())),
                    label(&Value::String(provider.into())),
                    counts,
                ));
            }
            if messages.is_empty() {
                Record::Gap
            } else {
                Record::Messages {
                    call,
                    rows: messages,
                    gap,
                }
            }
        }
        ("pi", Some("tool_execution_start"))
            if v["toolName"] == "subagent" && v["toolCallId"].is_string() =>
        {
            Record::SubagentStarted(v["toolCallId"].as_str().unwrap_or_default().into())
        }
        ("codex", Some("session_meta")) => {
            if p["id"] != id {
                return Err("session mismatch".into());
            }
            Record::Provider(label(&p["model_provider"]))
        }
        ("codex", Some("turn_context")) => Record::Model(label(&p["model"])),
        ("codex", Some("event_msg")) if p["type"] == "token_count" && !p["info"].is_null() => {
            let u = &p["info"]["total_token_usage"];
            Record::Cumulative(
                [
                    "input_tokens",
                    "cached_input_tokens",
                    "cache_write_input_tokens",
                    "output_tokens",
                ]
                .map(|k| u[k].as_u64()),
            )
        }
        ("claude", Some("assistant")) => {
            let m = &v["message"];
            if v["sessionId"] != id.split('/').next().unwrap_or_default() || !m["id"].is_string() {
                return Ok(Record::Gap);
            }
            let u = &m["usage"];
            Record::Message {
                key: format!("{}:{}", v["requestId"], m["id"]),
                model: label(&m["model"]),
                provider: "anthropic".into(),
                counts: [
                    "input_tokens",
                    "cache_read_input_tokens",
                    "cache_creation_input_tokens",
                    "output_tokens",
                ]
                .map(|k| u[k].as_u64()),
                gap: false,
            }
        }
        _ => Record::Skip,
    })
}

pub fn messages(
    db: &Connection,
    id: &str,
    offset: u64,
    mut emit: impl FnMut(u64, Record) -> Result<()>,
) -> Result<u64> {
    let mut last = offset;
    db.query_row("SELECT 1 FROM session WHERE id=?", [id], |_| Ok(()))?;
    let mut stmt = db.prepare("SELECT id,time_updated,data FROM message WHERE session_id=? AND time_updated>=? ORDER BY time_updated")?;
    let mut rows = stmt.query(params![id, offset as i64])?;
    while let Some(r) = rows.next()? {
        let updated = u64::try_from(r.get::<_, i64>(1)?)?;
        let m: Value = serde_json::from_str(&r.get::<_, String>(2)?)?;
        if m["role"] == "assistant" {
            let u = &m["tokens"];
            let provider = label(&m["providerID"]);
            let model = label(&m["modelID"]);
            let counts = [
                u["input"].as_u64(),
                u["cache"]["read"].as_u64(),
                u["cache"]["write"].as_u64(),
                u["output"].as_u64(),
            ];

            let at = m["time"]["completed"]
                .as_u64()
                .unwrap_or(if updated >= 100_000_000_000_000 {
                    updated / 1000
                } else {
                    updated
                });
            emit(
                at,
                Record::Message {
                    key: r.get(0)?,
                    model,
                    provider,
                    counts,
                    gap: false,
                },
            )?;
        }
        last = updated;
    }
    Ok(last)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pi_discovery_accepts_no_sessions_and_reads_only_the_header() {
        let home = tempfile::tempdir().unwrap();
        let mut sessions = Sessions::new();
        pi(&mut sessions, home.path()).unwrap();

        let folder = home.path().join(".pi/agent/sessions/project");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("one.jsonl");
        let header = json!({"type":"session","id":"one"}).to_string();
        let mut bytes = header.into_bytes();
        bytes.push(b'\n');
        bytes.extend(std::iter::repeat_n(b'x', 2 * 1024 * 1024));
        fs::write(&path, bytes).unwrap();
        sessions.insert(("pi".into(), "one".into()), Session::default());
        pi(&mut sessions, home.path()).unwrap();
        assert_eq!(sessions[&("pi".into(), "one".into())].path, Some(path));
    }

    #[test]
    fn pi_parent_and_child_usage_keep_distinct_identities() {
        let parent = json!({
            "id": "event-parent",
            "type": "message",
            "message": {
                "role": "assistant",
                "provider": "opengateway",
                "model": "deepseek/deepseek-v4.1-flash-eco",
                "responseId": "response-parent",
                "usage": {"input": 10, "cacheRead": 4, "cacheWrite": 2, "output": 3}
            }
        });
        match record("pi", "session", &parent).unwrap() {
            Record::Message {
                key,
                model,
                provider,
                counts,
                ..
            } => {
                assert_eq!(key, "response-parent");
                assert_eq!(provider, "opengateway");
                assert_eq!(model, "deepseek/deepseek-v4.1-flash-eco");
                assert_eq!(counts, [Some(10), Some(4), Some(2), Some(3)]);
            }
            _ => panic!("parent usage was not a message"),
        }
        let child = json!({
            "id": "event-tool",
            "type": "message",
            "message": {
                "role": "toolResult",
                "toolName": "subagent",
                "toolCallId": "call-review",
                "details": {"results": [{
                    "agent": "reviewer",
                    "provider": "opengateway",
                    "model": "opengateway/deepseek/deepseek-v4.1-flash-eco",
                    "usage": {"input": 7, "cacheRead": 5, "cacheWrite": 1, "output": 6}
                }]}
            }
        });
        match record("pi", "session", &child).unwrap() {
            Record::Messages { rows, .. } => {
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0].0, "call-review:0:0");
                assert_eq!(rows[0].1, "deepseek/deepseek-v4.1-flash-eco");
                assert_eq!(rows[0].3, [Some(7), Some(5), Some(1), Some(6)]);
            }
            _ => panic!("child usage was not a batch"),
        }
    }

    #[test]
    fn pi_tool_result_without_usage_is_a_gap() {
        let child = json!({"type":"message","id":"e","message":{"role":"toolResult","toolName":"subagent","details":{}}});
        assert!(matches!(
            record("pi", "session", &child).unwrap(),
            Record::Gap
        ));
    }

    #[test]
    fn pi_interrupted_child_keeps_valid_siblings_and_marks_a_gap() {
        let child = json!({
            "type":"message",
            "id":"e",
            "message":{
                "role":"toolResult",
                "toolName":"subagent",
                "toolCallId":"call-review",
                "details":{"results":[
                    {"status":"completed","provider":"opengateway","model":"deepseek/deepseek-v4.1-flash-eco","usage":{"input":7}},
                    {"status":"aborted","provider":"opengateway","model":"deepseek/deepseek-v4.1-flash-eco","usage":{"input":3}}
                ]}
            }
        });
        match record("pi", "session", &child).unwrap() {
            Record::Messages { rows, gap, .. } => {
                assert_eq!(rows.len(), 2);
                assert!(gap);
            }
            _ => panic!("interrupted child did not preserve its usage"),
        }
    }
    #[test]
    fn completed_pi_child_with_a_missing_counter_is_incomplete() {
        let child = json!({
            "id": "event-tool",
            "type": "message",
            "message": {
                "role": "toolResult",
                "toolName": "subagent",
                "toolCallId": "call-partial",
                "details": {"results": [{
                    "provider": "opengateway",
                    "model": "deepseek/deepseek-v4.1-flash-eco",
                    "status": "completed",
                    "usage": {"input": 10}
                }]}
            }
        });
        match record("pi", "session", &child).unwrap() {
            Record::Messages { rows, gap, .. } => {
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0].3, [Some(10), None, None, None]);
                assert!(gap);
            }
            _ => panic!("partial child usage was not retained with a gap"),
        }
    }
}
