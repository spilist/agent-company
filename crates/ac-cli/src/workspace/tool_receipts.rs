//! Minimal hook-fenced tool receipts: register, claim, close.
//! Fail-open: a missing or closed token leaves a claim unknown, never a fence.
//! No report fences, no retries, no session retirement.

use super::{Result, generated, lifecycle, store};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub session: String,
    pub tool: String,
    pub transcript: String,
    pub command_digest: String,
}

pub fn register(db: &Connection, actor: &str, obs: &Observation) -> Result<Value> {
    let current = lifecycle::main_session(db)?.as_deref() == Some(actor);
    let session = store::load_session(db, actor)?;
    let _supported = ac_agents::agent(&session.engine).is_some();
    // Slim: treat any registered agent as supported; keep bound check.
    let bound = session.provider_session == obs.session;
    let valid = obs.session.len() <= 256
        && !obs.tool.is_empty()
        && obs.tool.len() <= 256
        && obs.transcript.len() <= 4096
        && std::path::Path::new(&obs.transcript).is_absolute()
        && is_digest(&obs.command_digest);
    if !generated::tool_observation_allowed(current, bound, valid, true) {
        return Err("Tool observation does not match an active main session".into());
    }
    let existing: Option<(String, String, String, bool)> = db
        .query_row(
            "SELECT token,transcript,command_digest,closed FROM workspace_tool_receipts WHERE actor=?1 AND provider_session=?2 AND tool_id=?3",
            params![actor, obs.session, obs.tool],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    if let Some((token, transcript, command, closed)) = existing {
        if crate::workspace::generated::tool_observation_replay_allowed(
            transcript == obs.transcript && command == obs.command_digest,
            !closed,
        ) {
            return Ok(json!({"token": token}));
        }
        return Err("The tool invocation observation has changed or is closed".into());
    }
    let count: i64 = db.query_row("SELECT count(*) FROM workspace_tool_receipts", [], |r| {
        r.get(0)
    })?;
    if !generated::tool_observation_allowed(current, bound, valid, count < 4096) {
        return Err("Tool receipt capacity is full".into());
    }
    let mut secret = [0u8; 32];
    getrandom::fill(&mut secret).map_err(|_| "Cannot generate tool receipt")?;
    let token: String = secret.iter().map(|b| format!("{b:02x}")).collect();
    db.execute(
        "INSERT INTO workspace_tool_receipts(token,actor,provider_session,tool_id,transcript,command_digest,expires_at,closed) VALUES(?1,?2,?3,?4,?5,?6,unixepoch('now')+120,0)",
        params![token, actor, obs.session, obs.tool, obs.transcript, obs.command_digest],
    )?;
    Ok(json!({"token": token}))
}

fn is_digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn claim(db: &Connection, actor: &str, token: &str, task: &str) -> Result<bool> {
    if !is_digest(token) {
        return Ok(false);
    }
    let current = lifecycle::main_session(db)?.as_deref() == Some(actor);
    if !current {
        return Ok(false);
    }
    let session = store::load_session(db, actor)?;
    let receipt: Option<(String, String, bool, bool)> = db
        .query_row(
            "SELECT actor,provider_session,expires_at>=unixepoch('now'),closed=0 FROM workspace_tool_receipts WHERE token=?1",
            [token],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let (live, open, bound) = receipt.map_or((false, false, false), |(o, p, l, oo)| {
        (l, oo, o == actor && p == session.provider_session)
    });
    let unbound: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM tasks WHERE id=?1) AND NOT EXISTS(SELECT 1 FROM workspace_tool_claims WHERE task=?1)",
        [task],
        |r| r.get(0),
    )?;
    // One token bound to one task; a token already claimed for another task must not rebind.
    let token_unused: bool = db.query_row(
        "SELECT NOT EXISTS(SELECT 1 FROM workspace_tool_claims WHERE invocation_token=?1 AND task!=?2)",
        params![token, task],
        |r| r.get(0),
    )?;
    let count: i64 = db.query_row(
        "SELECT count(*) FROM workspace_tool_claims WHERE state='pending'",
        [],
        |r| r.get(0),
    )?;
    if !generated::tool_claim_allowed(
        live,
        open,
        current,
        bound,
        unbound && token_unused,
        count < 4096,
    ) {
        return Ok(false);
    }
    let changed = db.execute(
        "INSERT INTO workspace_tool_claims(task,invocation_token,actor,provider_session,tool_id,transcript,command_digest,state) \
         SELECT ?1,token,actor,provider_session,tool_id,transcript,command_digest,'pending' \
         FROM workspace_tool_receipts WHERE token=?2 AND actor=?3 AND provider_session=?4 AND closed=0 AND expires_at>=unixepoch('now') ON CONFLICT(task) DO NOTHING",
        params![task, token, actor, session.provider_session],
    )?;
    Ok(changed == 1)
}

pub fn close(db: &Connection, actor: &str, session: &str, tool: &str) -> Result<()> {
    db.execute(
        "UPDATE workspace_tool_receipts SET closed=1 WHERE actor=?1 AND provider_session=?2 AND tool_id=?3",
        params![actor, session, tool],
    )?;
    Ok(())
}
