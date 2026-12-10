//! Hook-fenced observations of main-session tool invocations.
//!
//! The hook and ordinary tool processes run as the same operating-system user. These
//! receipts fence ordinary stale and concurrent invocations, not a malicious process
//! with the same credentials. They do not establish ancestry or human authorship.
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

/// Register one invocation while the provider's pre-tool hook knows its identity.
pub fn register(db: &Connection, actor: &str, observation: &Observation) -> Result<Value> {
    let current = lifecycle::main_session(db)?.as_deref() == Some(actor);
    let session = store::load_session(db, actor)?;
    let supported = ac_agents::agent(&session.engine).is_some_and(|agent| agent.tool_context());
    let bound = session.provider_session == observation.session;
    let valid = observation.session.len() <= 256
        && !observation.tool.is_empty()
        && observation.tool.len() <= 256
        && observation.transcript.len() <= 4096
        && std::path::Path::new(&observation.transcript).is_absolute()
        && digest(&observation.command_digest);
    if !generated::tool_observation_allowed(current, supported, bound, valid, true) {
        return Err("Tool observation does not match an active, supported main session".into());
    }
    let retired: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_retired_tool_sessions WHERE provider_session=?1)",
        [&observation.session],
        |r| r.get(0),
    )?;
    if !generated::tool_session_available(retired) {
        return Err("This provider session was permanently retired; register and bind a fresh provider session".into());
    }
    // Retain a bounded tombstone even when the invocation created no tasks: a
    // delayed duplicate pre-hook event must never reopen a completed tool.
    db.execute("INSERT OR IGNORE INTO workspace_tool_closed(actor,provider_session,tool_id) SELECT actor,provider_session,tool_id FROM workspace_tool_receipts WHERE closed=1 OR expires_at<unixepoch('now') LIMIT MAX(0,262144-(SELECT count(*) FROM workspace_tool_closed))", [])?;
    db.execute("DELETE FROM workspace_tool_receipts WHERE (closed=1 OR expires_at<unixepoch('now')) AND EXISTS(SELECT 1 FROM workspace_tool_closed t WHERE t.actor=workspace_tool_receipts.actor AND t.provider_session=workspace_tool_receipts.provider_session AND t.tool_id=workspace_tool_receipts.tool_id) AND NOT EXISTS(SELECT 1 FROM workspace_tool_claims c WHERE c.invocation_token=workspace_tool_receipts.token AND (c.state='pending' OR (c.state='unknown' AND c.reason='The paired tool completion was not observed'))) AND NOT EXISTS(SELECT 1 FROM workspace_terminal_followups f WHERE f.invocation_token=workspace_tool_receipts.token AND f.state='pending')", [])?;
    let closed: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_tool_closed WHERE actor=?1 AND provider_session=?2 AND tool_id=?3)",params![actor,observation.session,observation.tool],|r|r.get(0))?;
    if closed {
        return Err("The tool invocation observation is closed".into());
    }
    let existing: Option<(String, String, String, bool)> = db.query_row(
        "SELECT token,transcript,command_digest,closed FROM workspace_tool_receipts WHERE actor=?1 AND provider_session=?2 AND tool_id=?3",
        params![actor,observation.session,observation.tool], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)),
    ).optional()?;
    if let Some((token, transcript, command, closed)) = existing {
        if !generated::tool_observation_replay_allowed(
            transcript == observation.transcript && command == observation.command_digest,
            !closed,
        ) {
            return Err("The tool invocation observation has changed or is closed".into());
        }
        return Ok(json!({"token":token}));
    }
    let count: i64 = db.query_row("SELECT count(*) FROM workspace_tool_receipts", [], |r| {
        r.get(0)
    })?;
    if !generated::tool_observation_allowed(current, supported, bound, valid, count < 4096) {
        return Err("Tool receipt capacity is full".into());
    }
    let mut secret = [0u8; 32];
    getrandom::fill(&mut secret).map_err(|_| "Cannot generate tool receipt")?;
    let token: String = secret.iter().map(|b| format!("{b:02x}")).collect();
    db.execute("INSERT INTO workspace_tool_receipts(token,actor,provider_session,tool_id,transcript,command_digest,expires_at,closed) VALUES(?1,?2,?3,?4,?5,?6,unixepoch('now')+120,0)", params![token,actor,observation.session,observation.tool,observation.transcript,observation.command_digest])?;
    super::terminal_followup::enqueue(db, &token)?;
    Ok(json!({"token":token}))
}

fn digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Bind one successfully admitted open to its active tool invocation. Many opens
/// may share a tool invocation, but each task is bound only once. Called in the
/// same transaction as open; a missing/closed/stale token leaves the source unknown.
pub fn claim(
    db: &Connection,
    actor: &str,
    token: &str,
    request_digest: &str,
    task: &str,
) -> Result<bool> {
    if !digest(token) || !digest(request_digest) {
        return Ok(false);
    }
    let current = lifecycle::main_session(db)?.as_deref() == Some(actor);
    if !current {
        return Ok(false);
    }
    let session = store::load_session(db, actor)?;
    let supported = ac_agents::agent(&session.engine).is_some_and(|agent| agent.tool_context());
    let receipt: Option<(String,String,bool,bool)> = db.query_row("SELECT actor,provider_session,expires_at>=unixepoch('now'),closed=0 FROM workspace_tool_receipts WHERE token=?1",[token],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional()?;
    let (live, open, bound) =
        receipt.map_or((false, false, false), |(owner, provider, live, open)| {
            (
                live,
                open,
                owner == actor && provider == session.provider_session && supported,
            )
        });
    let unbound: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM tasks WHERE id=?1) AND NOT EXISTS(SELECT 1 FROM workspace_tool_claims WHERE task=?1)",
        [task],
        |r| r.get(0),
    )?;
    let count = active_claims(db)?;
    if !generated::tool_claim_allowed(live, open, current, bound, unbound, count < 4096) {
        return Ok(false);
    }
    let changed = db.execute("INSERT INTO workspace_tool_claims(task,invocation_token,actor,provider_session,tool_id,transcript,command_digest,request_digest,state) SELECT ?1,token,actor,provider_session,tool_id,transcript,command_digest,?4,'pending' FROM workspace_tool_receipts WHERE token=?2 AND actor=?3 AND provider_session=?5 AND closed=0 AND expires_at>=unixepoch('now') ON CONFLICT(task) DO NOTHING",params![task,token,actor,request_digest,session.provider_session])?;
    Ok(changed == 1)
}

/// Historical claims stay pinned one per durable task, but do not consume the
/// active-work limit. Unknown or damaged task phases count conservatively.
pub(super) fn active_claims(db: &Connection) -> Result<usize> {
    let mut query = db.prepare("SELECT COALESCE(json_extract(t.document,'$.state.phase'),'') FROM workspace_tool_claims c LEFT JOIN tasks t ON t.id=c.task")?;
    let phases = query.query_map([], |r| r.get::<_, String>(0))?;
    let mut count = 0;
    for phase in phases {
        if generated::tool_claim_counts_capacity(&phase?) {
            count += 1;
        }
    }
    Ok(count)
}

/// End the invocation at post-tool; a later child cannot reuse its token.
pub fn close(db: &Connection, actor: &str, session: &str, tool: &str) -> Result<()> {
    let retired: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_retired_tool_sessions WHERE provider_session=?1)",
        [session],
        |r| r.get(0),
    )?;
    if !generated::tool_session_available(retired) {
        return Ok(());
    }
    db.execute("UPDATE workspace_tool_receipts SET closed=1 WHERE actor=?1 AND provider_session=?2 AND tool_id=?3",params![actor,session,tool])?;
    let tasks: Vec<String> = db.prepare("SELECT task FROM workspace_tool_claims WHERE state='unknown' AND reason='The paired tool completion was not observed' AND invocation_token IN (SELECT token FROM workspace_tool_receipts WHERE actor=?1 AND provider_session=?2 AND tool_id=?3 AND closed=1)")?.query_map(params![actor,session,tool], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    for task in &tasks {
        super::terminal_followup::initial_retry(db, task)?;
    }
    db.execute("UPDATE workspace_tool_claims SET state='pending',reason=NULL WHERE state='unknown' AND reason='The paired tool completion was not observed' AND invocation_token IN (SELECT token FROM workspace_tool_receipts WHERE actor=?1 AND provider_session=?2 AND tool_id=?3 AND closed=1)",params![actor,session,tool])?;
    Ok(())
}

/// Permanently fence an inactive provider session before reclaiming its tool
/// tombstones. Its historical task claims and pinned source heads remain intact.
pub fn retire(
    db: &Connection,
    actor: &str,
    provider: &str,
    abandon_unconfirmed: bool,
) -> Result<Value> {
    if actor != "commander" {
        return Err("Only the commander can retire a provider session".into());
    }
    let previous: Option<(i64,String,bool)> = db.query_row("SELECT compacted_tombstones,recorded_at,abandoned_unconfirmed FROM workspace_retired_tool_sessions WHERE provider_session=?1",[provider],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
    if let Some((compacted, recorded_at, abandoned)) = previous {
        return Ok(
            json!({"provider_session":provider,"retired":true,"compacted_tombstones":compacted,"recorded_at":recorded_at,"abandoned_unconfirmed":abandoned}),
        );
    }
    let registered: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_sessions WHERE json_extract(document,'$.provider_session')=?1)",[provider],|r|r.get(0))?;
    let current = lifecycle::main_session(db)?
        .map(|id| store::load_session(db, &id))
        .transpose()?;
    let inactive = current
        .as_ref()
        .is_none_or(|session| session.provider_session != provider);
    let live_receipts: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_tool_receipts WHERE provider_session=?1 AND closed=0 AND expires_at>=unixepoch('now'))",[provider],|r|r.get(0))?;
    let pending_claim: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_tool_claims WHERE provider_session=?1 AND state='pending')",[provider],|r|r.get(0))?;
    let unconfirmed_claim: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_tool_claims WHERE provider_session=?1 AND state='unknown' AND reason='The paired tool completion was not observed')",[provider],|r|r.get(0))?;
    let pending_followup: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_terminal_followups WHERE provider_session=?1 AND state='pending')",[provider],|r|r.get(0))?;
    if !generated::tool_session_retirement_allowed(
        actor == "commander",
        registered,
        inactive,
        !live_receipts,
        !pending_claim,
        !pending_followup,
        !unconfirmed_claim || abandon_unconfirmed,
    ) {
        return Err("Only the commander can retire a registered, inactive provider session after live receipts and pending captures settle; use --abandon-unconfirmed to leave expired unconfirmed sources permanently unknown".into());
    }
    let count: i64 = db.query_row(
        "SELECT count(*) FROM workspace_tool_closed WHERE provider_session=?1",
        [provider],
        |r| r.get(0),
    )?;
    db.execute("INSERT INTO workspace_retired_tool_sessions(provider_session,retired_by,recorded_at,compacted_tombstones,abandoned_unconfirmed) VALUES(?1,?2,strftime('%Y-%m-%dT%H:%M:%fZ','now'),?3,?4)",params![provider,actor,count,abandon_unconfirmed])?;
    if abandon_unconfirmed {
        db.execute("UPDATE workspace_tool_claims SET reason='The provider session was retired before tool completion was confirmed; this source remains unknown' WHERE provider_session=?1 AND state='unknown' AND reason='The paired tool completion was not observed'",[provider])?;
    }
    let compacted = db.execute(
        "DELETE FROM workspace_tool_closed WHERE provider_session=?1",
        [provider],
    )?;
    db.execute(
        "DELETE FROM workspace_tool_receipts WHERE provider_session=?1",
        [provider],
    )?;
    let recorded_at: String = db.query_row(
        "SELECT recorded_at FROM workspace_retired_tool_sessions WHERE provider_session=?1",
        [provider],
        |r| r.get(0),
    )?;
    Ok(
        json!({"provider_session":provider,"retired":true,"compacted_tombstones":compacted,"recorded_at":recorded_at,"abandoned_unconfirmed":abandon_unconfirmed}),
    )
}

#[cfg(test)]
#[path = "tool_receipts_test.rs"]
mod tests;
