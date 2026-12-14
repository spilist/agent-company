//! Locate registered sessions and their children, and expose only usage fields.
use crate::Result;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

/// Unix-millisecond spans `[start, end)` in which a session held a role; `None` is still open.
pub type Spans = Vec<(u64, Option<u64>)>;

/// A child inherits the spans of the session that spawned it, so its usage keeps its owner's role.
#[derive(Default)]
pub struct Session {
    pub main: Spans,
    pub work: Spans,
    pub child: bool,
    pub path: Option<PathBuf>,
}
pub type Sessions = BTreeMap<(String, String), Session>;

fn descendants(db: &Connection, sessions: &mut Sessions, cli: &str, sql: &str) -> Result<()> {
    let mut stmt = db.prepare(sql)?;
    let mut pending: Vec<_> = sessions.keys().filter(|(c, _)| c == cli).cloned().collect();
    while let Some(parent) = pending.pop() {
        let (main, work) = sessions
            .get(&parent)
            .map(|p| (p.main.clone(), p.work.clone()))
            .unwrap_or_default();
        for child in stmt.query_map([&parent.1], |r| r.get::<_, String>(0))? {
            let key = (cli.to_owned(), child?);
            let session = sessions.entry(key.clone()).or_default();
            // A registered child may be reached before its own parent's spans arrive;
            // revisit it whenever it gains spans so its descendants inherit them too.
            let mut grew = !session.child;
            for (from, to) in [(&main, &mut session.main), (&work, &mut session.work)] {
                for span in from {
                    if !to.contains(span) {
                        to.push(*span);
                        grew = true;
                    }
                }
            }
            if grew {
                session.child = true;
                pending.push(key)
            }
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
        "SELECT child_thread_id FROM thread_spawn_edges WHERE parent_thread_id=?",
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
            let (main, work) = (s.main.clone(), s.work.clone());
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
                            main: main.clone(),
                            work: work.clone(),
                            child: true,
                            path: Some(file),
                        },
                    );
                }
            }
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
    let path = std::env::var_os("OPENCODE_DB")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share/opencode/opencode.db"));
    let open = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok();
    let open_ok = open.as_ref().is_some_and(|db| {
        descendants(
            db,
            sessions,
            "opencode",
            "SELECT id FROM session WHERE parent_id=?",
        )
        .is_ok()
    });

    Discovery {
        messages: open,
        complete: BTreeMap::from([
            ("codex", codex_ok),
            ("claude", claude_ok),
            ("opencode", open_ok),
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
    },
    Gap,
    Skip,
}

pub fn record(cli: &str, id: &str, v: &Value) -> Result<Record> {
    let p = &v["payload"];
    Ok(match (cli, v["type"].as_str()) {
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
                },
            )?;
        }
        last = updated;
    }
    Ok(last)
}
