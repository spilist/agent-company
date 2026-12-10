//! Verify a local provider transcript locator before using it as creation context.
use super::{Result, origin, types::Capture};
use crate::{conversations, journal::Source, storage};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub struct Context {
    pub projection: Value,
    pub session: String,
}

/// A failure leaves the open unlinked; callers must not substitute the delegation as its request.
pub fn prepare(root: &Path, actor: &str, capture: &Capture) -> Result<Context> {
    let projects = PathBuf::from(std::env::var_os("HOME").ok_or("Missing home")?)
        .join(".claude/projects")
        .canonicalize()?;
    prepare_in(root, actor, capture, &projects)
}

fn prepare_in(root: &Path, actor: &str, capture: &Capture, projects: &Path) -> Result<Context> {
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    if super::lifecycle::main_session(&db)?.as_deref() != Some(actor) {
        return Err("Capture belongs only to the current main session".into());
    }
    let session = super::store::load_session(&db, actor)?;
    if session.engine != "claude" || session.provider_session != capture.session {
        return Err("Capture does not name the authenticated provider session".into());
    }
    let path = Path::new(&capture.transcript).canonicalize()?;
    let filename = format!("{}.jsonl", capture.session);
    if !path.starts_with(&projects)
        || path.file_name().and_then(|v| v.to_str()) != Some(filename.as_str())
    {
        return Err("Capture is not the provider session's local transcript".into());
    }
    let snapshot = ac_agents::claude_lineage::snapshot(&path)?;
    if storage::digest(&snapshot.bytes) != capture.digest {
        return Err("Captured transcript changed before it was archived".into());
    }
    let events =
        ac_agents::claude_lineage::sources(&snapshot.records, &capture.session, &capture.tool_id)?;
    let receipt = conversations::import("claude", root, &[path])?
        .into_iter()
        .next()
        .ok_or("Archive returned no receipt")?;
    if receipt.session != capture.session
        || receipt.snapshot != capture.digest
        || receipt.deferred_bytes != 0
    {
        return Err("Archive does not match the captured complete transcript".into());
    }
    let events: Vec<_> = events
        .into_iter()
        .filter(|e| e.kind == "message" && e.origin != "tool")
        .collect();
    let texts: Vec<String> = events
        .iter()
        .map(|e| {
            e.content
                .iter()
                .filter_map(|p| p["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect();
    let (read, mentions) = super::delivery_mentions(root, &capture.session, &texts)?;
    if !read {
        return Err("Workspace delivery provenance is unavailable".into());
    }
    let rows: Vec<_> = events
        .iter()
        .zip(mentions)
        .map(|(event, mentions)| {
            let m = ac_agents::marks(Some("claude"), event);
            origin::Row {
                person: m.person,
                marked: origin::marked(m.automated, m.meta, m.summary, m.sidechain, m.headless),
                mentions,
            }
        })
        .collect();
    let senders = super::attribute_all(&rows);
    let mut messages = Vec::new();
    let mut uncertain = false;
    for (event, sender) in events.into_iter().zip(senders) {
        match sender {
            origin::Sender::Person if ac_agents::citable(Some("claude"), &event) => {
                let source = Source {
                    session: capture.session.clone(),
                    event: event.id.clone(),
                    snapshot: receipt.snapshot.clone(),
                };
                messages.push(json!({"source":source,"event":event}));
            }
            origin::Sender::Unknown => uncertain = true,
            _ => {}
        }
    }
    if serde_json::to_vec(&messages)?.len() > 1_048_576 {
        return Err("Captured input exceeds the bounded creation receipt".into());
    }
    // The child process can override the hook's environment. The ancestry belongs to the
    // named tool, but it is not proven to be the tool executing this open. Do not expose its
    // potentially unrelated prefix as the worker's request or claim complete delivery.
    Ok(Context {
        session: capture.session.clone(),
        projection: json!({"state":"unknown", "session":capture.session,"snapshot":receipt.snapshot,"candidate_count":messages.len(),"reason":if uncertain { "The tool locator is untrusted and some input origins are unknown" } else {"The tool locator is untrusted; task ancestry is not established"} }),
    })
}

/// Expose only associations for task threads visible in the caller's workspace projection.
pub fn project(db: &rusqlite::Connection, threads: &[super::types::Thread]) -> Result<Vec<Value>> {
    use rusqlite::OptionalExtension;
    let mut result = Vec::new();
    for thread in threads {
        let super::types::Target::Task { id } = &thread.target else {
            continue;
        };
        let Some(key) = id.strip_prefix("ws-").and_then(|s| s.strip_suffix("-task")) else {
            continue;
        };
        let value: Option<String> = db.query_row(
            "SELECT receipt FROM workspace_requests WHERE key=?1 AND json_extract(request,'$.command.operation')='open'",
            [key], |r| r.get(0),
        ).optional()?;
        if let Some(value) = value {
            let receipt: Value = serde_json::from_str(&value)?;
            let mut source = receipt.get("work_source").cloned().unwrap_or_else(|| json!({"state":"unknown", "reason":"This work has no verified terminal source context"}));
            source["task"] = json!(id);
            source["thread"] = json!(thread.id);
            result.push(source);
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn local_lineage_is_archived_but_untrusted_locator_stays_unknown() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("store");
        let projects = temporary.path().join("projects");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(projects.join("project")).unwrap();
        let db = storage::database(&root.join("journal.sqlite3")).unwrap();
        db.execute_batch("CREATE TABLE workspace_sessions(id TEXT PRIMARY KEY, document TEXT NOT NULL); CREATE TABLE workspace_commissions(role TEXT, session TEXT, revoked_at TEXT); CREATE TABLE workspace_deliveries(id TEXT PRIMARY KEY,document TEXT NOT NULL);").unwrap();
        db.execute("INSERT INTO workspace_sessions VALUES('main',?1)", [json!({"id":"main","engine":"claude","provider_session":"provider","label":"Main","registered_at":"now"}).to_string()]).unwrap();
        db.execute(
            "INSERT INTO workspace_commissions VALUES('main','main',NULL)",
            [],
        )
        .unwrap();
        drop(db);
        let transcript = projects.join("project/provider.jsonl");
        let prompt = json!({"uuid":"one","parentUuid":null,"sessionId":"provider","timestamp":"2026-12-10T00:00:00Z","type":"user","isSidechain":false,"promptSource":"typed","origin":{"kind":"human"},"message":{"role":"user","content":"First request, including every clause"}});
        let tool = json!({"uuid":"two","parentUuid":"one","sessionId":"provider","timestamp":"2026-12-10T00:00:01Z","type":"assistant","isSidechain":false,"message":{"role":"assistant","content":[{"type":"tool_use","id":"tool","name":"Bash"}]}});
        let bytes = format!("{prompt}\n{tool}\n");
        fs::write(&transcript, &bytes).unwrap();
        let mut capture = Capture {
            session: "provider".into(),
            tool_id: "tool".into(),
            transcript: transcript.to_string_lossy().into_owned(),
            digest: storage::digest(bytes.as_bytes()),
        };
        let context = prepare_in(&root, "main", &capture, &projects).unwrap();
        assert_eq!(context.projection["state"], "unknown");
        assert_eq!(context.projection["candidate_count"], 1);
        assert!(context.projection.get("messages").is_none());
        assert!(root.join("conversations.sqlite3").exists());
        assert!(prepare_in(&root, "other", &capture, &projects).is_err());
        capture.digest = "0".repeat(64);
        assert!(prepare_in(&root, "main", &capture, &projects).is_err());
    }
}
