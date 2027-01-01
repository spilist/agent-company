use super::model::{Session, Sessions, open_unchanged_regular};
use crate::Result;
use rusqlite::Connection;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
};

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

pub(super) fn codex_paths(db: &Connection, sessions: &mut Sessions) -> Result<usize> {
    let ids: Vec<String> = sessions
        .keys()
        .filter(|(cli, _)| cli == "codex")
        .map(|(_, id)| id.clone())
        .collect();
    let mut queries = 0;
    for chunk in ids.chunks(500) {
        queries += 1;
        let placeholders = vec!["?"; chunk.len()].join(",");
        let sql = format!("SELECT id, rollout_path FROM threads WHERE id IN ({placeholders})");
        let mut stmt = db.prepare(&sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(chunk.iter()))?;
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let rollout: String = row.get(1)?;
            if let Some(session) = sessions.get_mut(&("codex".into(), id)) {
                session.path = Some(PathBuf::from(rollout));
            }
        }
    }
    Ok(queries)
}

pub(super) fn codex(sessions: &mut Sessions, home: &Path) -> Result<()> {
    let mut vars = crate::Vars::from([(std::ffi::OsString::from("HOME"), home.as_os_str().into())]);
    if let Some(path) = std::env::var_os("CODEX_HOME") {
        vars.insert("CODEX_HOME".into(), path);
    }
    let db = crate::agents::codex_state(&vars)?;
    let edges = descendants(
        &db,
        sessions,
        "codex",
        "SELECT parent_thread_id,child_thread_id FROM thread_spawn_edges",
    );
    codex_paths(&db, sessions)?;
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

pub(super) fn pi(sessions: &mut Sessions, home: &Path) -> Result<()> {
    let root = std::env::var_os("PI_CODING_AGENT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".pi/agent"))
        .join("sessions");
    let mut known_unchanged = BTreeSet::new();
    let mut unresolved = false;
    for ((cli, _), session) in sessions.iter_mut() {
        if cli != "pi" {
            continue;
        }
        let unchanged = session.known.as_ref().is_some_and(|known| {
            known.path.starts_with(&root)
                && open_unchanged_regular(&known.path, &known.fingerprint)
                    .is_ok_and(|(_, _, matched)| matched)
        });
        if unchanged {
            if let Some(known) = &session.known {
                session.path = Some(known.path.clone());
                known_unchanged.insert(known.path.clone());
            }
        } else {
            unresolved = true;
        }
    }
    if !unresolved {
        return Ok(());
    }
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
            } else if path.extension().is_some_and(|ext| ext == "jsonl")
                && !known_unchanged.contains(&path)
            {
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
