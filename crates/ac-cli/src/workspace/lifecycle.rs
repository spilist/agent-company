use super::{Result, generated, operations::nonblank, types::*};
use crate::journal;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::path::Path;

pub fn all(db: &Connection) -> Result<Vec<CommissionView>> {
    db.prepare("SELECT document,generation,session,revoked_at,revocation_reason FROM workspace_commissions ORDER BY id")?
        .query_map([], |r| Ok((r.get::<_, String>(0)?,r.get::<_, i64>(1)?,r.get(2)?,r.get(3)?,r.get(4)?)))?
        .map(|r| {
            let (document,generation,session,revoked_at,revocation_reason) = r?;
            Ok(CommissionView { commission:serde_json::from_str(&document)?,generation:u64::try_from(generation)?,session,revoked_at,revocation_reason })
        }).collect()
}

pub fn matches(
    c: &CommissionView,
    actor: &str,
    target: Option<&str>,
    capability: Capability,
    generation: u64,
) -> bool {
    generated::commissioned(
        c.session.as_deref() == Some(actor),
        super::authority::scope_matches(&c.commission.scope, target),
        c.commission.capabilities.contains(&capability),
        c.revoked_at.is_some(),
        c.generation == generation,
        c.commission.sessions.iter().any(|s| s == actor),
    )
}

pub fn main_session(db: &Connection) -> Result<Option<String>> {
    Ok(db
        .query_row(
            "SELECT session FROM workspace_commissions WHERE role='main' AND revoked_at IS NULL",
            [],
            |r| r.get::<_, Option<String>>(0),
        )
        .optional()?
        .flatten())
}

pub fn authority(db: &Connection, request: &Request, facts: &mut generated::Facts) -> Result<()> {
    if let Command::Bind {
        commission,
        generation,
        session,
        ..
    } = &request.command
    {
        let commissions = all(db)?;
        if let Some(c) = commissions.iter().find(|c| c.commission.id == *commission) {
            facts.lifecycle = c.revoked_at.is_none()
                && c.generation == *generation
                && (request.actor == "commander"
                    || c.session.as_deref() == Some(&request.actor)
                    || request.actor == *session);
            facts.enrolled = c.commission.sessions.contains(session)
                && super::store::load_session(db, session).is_ok();
        }
    }
    Ok(())
}

pub fn execute(db: &Connection, root: &Path, request: &Request, at: &str) -> Result<Value> {
    match &request.command {
        Command::Commission {
            role,
            sessions,
            scope,
            capabilities,
            source,
            reason,
        } => {
            if role != "main" || sessions.is_empty() || capabilities.is_empty() {
                return Err(
                    "A main commission requires an explicit enrolled set and capabilities".into(),
                );
            }
            nonblank(reason, "Commission rationale")?;
            let mut unique = std::collections::BTreeSet::new();
            for session in sessions {
                super::store::load_session(db, session)?;
                if !unique.insert(session) {
                    return Err("Enrollment must not repeat a session".into());
                }
            }
            super::authority::validate_scope(db, scope)?;
            journal::intent::preserved(db, root, source)?;
            let c = Commission {
                id: request.key.clone(),
                role: role.clone(),
                sessions: sessions.clone(),
                scope: scope.clone(),
                capabilities: capabilities.clone(),
                source: source.clone(),
                reason: reason.clone(),
                issuer: request.actor.clone(),
                recorded_at: at.into(),
            };
            db.execute(
                "INSERT INTO workspace_commissions(id,role,document) VALUES(?1,?2,?3)",
                params![c.id, role, serde_json::to_string(&c)?],
            )?;
            Ok(serde_json::to_value(c)?)
        }
        Command::Bind {
            commission,
            generation,
            session,
            reason,
            evidence,
        } => {
            nonblank(reason, "Replacement rationale")?;
            if !journal::evidence(evidence) {
                return Err("Binding requires retained enrollment or handoff evidence".into());
            }
            let provider = super::store::load_session(db, session)?.provider_session;
            let retired: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_retired_tool_sessions WHERE provider_session=?1)",[provider],|r|r.get(0))?;
            if !super::generated::tool_session_available(retired) {
                return Err("This provider session was permanently retired; register and bind a fresh provider session".into());
            }
            let previous: Option<String> = db.query_row(
                "SELECT session FROM workspace_commissions WHERE id=?1",
                [commission],
                |r| r.get(0),
            )?;
            if previous.as_ref() == Some(session) {
                return Err("This session already owns the role".into());
            }
            let changed = db.execute("UPDATE workspace_commissions SET session=?3,generation=generation+1 WHERE id=?1 AND generation=?2 AND revoked_at IS NULL",params![commission,i64::try_from(*generation)?,session])?;
            if changed != 1 {
                return Err("Commission generation or revocation changed; read it again".into());
            }
            super::delivery::linked::enroll(db)?;
            let routed = db.execute("UPDATE workspace_threads SET session=?1,generation=generation+1 WHERE route_role='main'",[session])?;
            super::delivery::linked::enroll(db)?;
            Ok(
                json!({"commission":commission,"generation":generation+1,"session":session,"previous":previous,"rerouted":routed,"reason":reason,"evidence":evidence,"reconciliation":"Inspect outstanding tasks, pending publications and uncertain effects; routing does not transfer an existing sortie."}),
            )
        }
        Command::RevokeCommission { commission, reason } => {
            nonblank(reason, "Revocation rationale")?;
            let changed=db.execute("UPDATE workspace_commissions SET revoked_at=?2,revocation_reason=?3 WHERE id=?1 AND revoked_at IS NULL",params![commission,at,reason])?;
            if changed != 1 {
                return Err("Commission is absent or already revoked".into());
            }
            super::delivery::linked::enroll(db)?;
            db.execute("UPDATE workspace_threads SET session=NULL,generation=generation+1 WHERE route_role='main'",[])?;
            Ok(json!({"commission":commission,"revoked_at":at,"reason":reason}))
        }
        _ => Err("A lifecycle operation is required".into()),
    }
}
