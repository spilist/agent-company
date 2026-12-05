use super::{Result, generated, types::*};
use crate::journal;
use rusqlite::{Connection, params};

pub fn grants(db: &Connection) -> Result<Vec<GrantView>> {
    db.prepare("SELECT document,revoked_at,revocation_reason FROM workspace_grants ORDER BY id")?
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get(1)?, row.get(2)?))
        })?
        .map(|row| {
            let (document, revoked_at, revocation_reason) = row?;
            Ok(GrantView {
                grant: serde_json::from_str(&document)?,
                revoked_at,
                revocation_reason,
            })
        })
        .collect()
}

fn matches(grant: &GrantView, actor: &str, target: Option<&str>, capability: Capability) -> bool {
    generated::granted(
        grant.grant.session == actor,
        match &grant.grant.scope {
            Scope::Company => true,
            Scope::Target { key } => target == Some(key.as_str()),
        },
        grant.grant.capabilities.contains(&capability),
        grant.revoked_at.is_some(),
    )
}

pub fn find(
    db: &Connection,
    actor: &str,
    target: Option<&str>,
    capability: Capability,
) -> Result<Option<Authority>> {
    if actor == "commander" {
        return Ok(Some(Authority::Commander));
    }
    Ok(grants(db)?
        .iter()
        .find(|g| matches(g, actor, target, capability))
        .map(|g| Authority::Grant {
            id: g.grant.id.clone(),
        }))
}

pub fn valid(
    db: &Connection,
    authority: &Authority,
    actor: &str,
    target: &str,
    capability: Capability,
) -> Result<bool> {
    match authority {
        Authority::Commander => Ok(actor == "commander"),
        Authority::Grant { id } => Ok(grants(db)?
            .iter()
            .any(|g| g.grant.id == *id && matches(g, actor, Some(target), capability))),
    }
}

pub fn execute(
    db: &Connection,
    root: &std::path::Path,
    request: &Request,
    at: &str,
) -> Result<serde_json::Value> {
    use super::operations::nonblank;
    match &request.command {
        Command::Grant {
            session,
            scope,
            capabilities,
            source,
            reason,
        } => {
            super::store::load_session(db, session)?;
            nonblank(reason, "Grant rationale")?;
            if capabilities.is_empty() {
                return Err("A grant must name its capabilities".into());
            }
            if let Scope::Target { key } = scope {
                let exists: bool = db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM workspace_threads WHERE target_key=?1)",
                    [key],
                    |r| r.get(0),
                )?;
                if !exists {
                    return Err("Grant scope must identify an existing stable target".into());
                }
            }
            journal::intent::preserved(db, root, source)?;
            let grant = Grant {
                id: request.key.clone(),
                issuer: request.actor.clone(),
                session: session.clone(),
                scope: scope.clone(),
                capabilities: capabilities.clone(),
                source: source.clone(),
                reason: reason.clone(),
                recorded_at: at.into(),
            };
            db.execute(
                "INSERT INTO workspace_grants(id,session,document) VALUES (?1,?2,?3)",
                params![grant.id, session, serde_json::to_string(&grant)?],
            )?;
            Ok(serde_json::to_value(grant)?)
        }
        Command::Revoke { grant, reason } => {
            nonblank(reason, "Revocation rationale")?;
            let changed = db.execute("UPDATE workspace_grants SET revoked_at=?2,revocation_reason=?3 WHERE id=?1 AND revoked_at IS NULL", params![grant,at,reason])?;
            if changed != 1 {
                return Err("Grant is absent or already revoked".into());
            }
            Ok(serde_json::json!({"grant":grant,"revoked_at":at,"reason":reason}))
        }
        _ => Err("A grant operation is required".into()),
    }
}
