use super::{Result, generated, types::*};
use crate::journal;
use rusqlite::{Connection, params};
use std::path::Path;

pub fn decision_authority(db: &Connection, request: &Request) -> Result<Option<Authority>> {
    let target = target_key(db, request)?;
    if let Some(capability) = generated::action_capability(request.command.action()) {
        return find(db, &request.actor, target.as_deref(), capability);
    }
    if matches!(request.command, Command::Question { .. }) && request.actor != "commander" {
        for capability in [Capability::Manage, Capability::Work] {
            if let Some(authority) = find(db, &request.actor, target.as_deref(), capability)? {
                return Ok(Some(authority));
            }
        }
    }
    Ok((request.actor == "commander").then_some(Authority::Commander))
}

pub fn another_respondent(db: &Connection, request: &Request, respondent: &str) -> Result<()> {
    if request.actor == respondent
        && request.actor != "commander"
        && find(
            db,
            &request.actor,
            target_key(db, request)?.as_deref(),
            Capability::Manage,
        )?
        .is_none()
    {
        return Err("A member's question must name another respondent".into());
    }
    Ok(())
}
pub fn target_key(db: &Connection, request: &Request) -> Result<Option<String>> {
    match &request.command {
        Command::Discuss { target, .. } => Ok(Some(target.key())),
        Command::ConcludeGoal { mission, .. } => Ok(Some(format!("mission:{mission}"))),
        _ => request
            .command
            .thread()
            .map(|id| Ok(super::target(db, id)?.key()))
            .transpose(),
    }
}
pub fn authority_text(db: &Connection, request: &Request) -> Result<String> {
    Ok(format!(
        "Authenticated workspace authority {}; the named consumer's assessment is recorded separately from independent critique and human acceptance.",
        serde_json::to_string(&decision_authority(db, request)?)?
    ))
}

pub fn grants(db: &Connection) -> Result<Vec<GrantView>> {
    views(db, "", [])
}

pub fn standing(db: &Connection) -> Result<Vec<GrantView>> {
    views(db, "WHERE revoked_at IS NULL", [])
}

pub fn held_by(db: &Connection, name: &str) -> Result<Vec<GrantView>> {
    let wanted = "WHERE id=?1||'-grant' OR json_extract(document,'$.session')=?1";
    views(db, wanted, [name])
}

fn views(db: &Connection, wanted: &str, named: impl rusqlite::Params) -> Result<Vec<GrantView>> {
    db.prepare(&format!(
        "SELECT document,revoked_at,revocation_reason FROM workspace_grants {wanted} ORDER BY id"
    ))?
    .query_map(named, |row| {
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
        grant.grant.scope.covers(target),
        grant.grant.capabilities.contains(&capability),
        grant.revoked_at.is_some(),
    )
}

fn stands_in(granted: &[GrantView], bound: &[CommissionView], actor: &str) -> bool {
    let named = |capabilities: &[Capability]| capabilities.contains(&Capability::StandIn);
    actor != "commander"
        && (granted
            .iter()
            .any(|g| g.grant.session == actor && named(&g.grant.capabilities))
            || bound.iter().any(|c| {
                c.commission.sessions.iter().any(|s| s == actor)
                    && named(&c.commission.capabilities)
            }))
}

const STAND_IN_GRANTS: &str = "WHERE session=?1 AND document LIKE '%\"stand_in\"%'";

pub(crate) fn barred(db: &Connection, actor: &str) -> Result<bool> {
    if actor == "commander" {
        return Ok(false);
    }
    let granted = views(db, STAND_IN_GRANTS, [actor])?;
    Ok(stands_in(&granted, &super::lifecycle::all(db)?, actor))
}

pub const SHUT: &str = "This session was given `stand_in` by a newer build. This build cannot keep that lock, so it serves the session nothing";

pub fn shut(root: &Path, actor: &str) -> Result<bool> {
    if matches!(actor, "commander" | "administration") {
        return Ok(false);
    }
    barred(
        &crate::storage::read_database(&root.join("journal.sqlite3"))?,
        actor,
    )
}

pub fn registered(db: &Connection, name: &str) -> bool {
    super::session_list::load_session(db, name).is_ok() && matches!(barred(db, name), Ok(false))
}

pub fn acting(request: &Request, registered: &dyn Fn(&str) -> bool) -> Result<()> {
    if let Some(acting) = &request.acting {
        if request.actor != "administration" {
            return Err("Only the administration key names an acting session".into());
        }
        if !generated::session_actor(acting, registered(acting)) {
            return Err("The acting session is not a registered session".into());
        }
    }
    Ok(())
}

pub fn source(db: &Connection, authority: &Authority) -> Result<Option<journal::Source>> {
    match authority {
        Authority::Commander => Ok(None),
        Authority::Grant { id } => Ok(Some(
            journal::store::load::<Grant>(
                db,
                "SELECT document FROM workspace_grants WHERE id=?1",
                id,
            )?
            .source,
        )),
        Authority::Commission { id, .. } => Ok(Some(
            journal::store::load::<Commission>(
                db,
                "SELECT document FROM workspace_commissions WHERE id=?1",
                id,
            )?
            .source,
        )),
    }
}

/// Check every scope before sharing a peer host, including grants on
/// other tasks and the current holder of each commission.
pub fn any_work(db: &Connection, actor: &str) -> Result<bool> {
    fn target(scope: &Scope) -> Option<&str> {
        match scope {
            Scope::Company => None,
            Scope::Target { key } => Some(key),
        }
    }
    if barred(db, actor)? {
        return Ok(false);
    }
    Ok(grants(db)?
        .iter()
        .any(|g| matches(g, actor, target(&g.grant.scope), Capability::Work))
        || super::lifecycle::all(db)?.iter().any(|c| {
            super::lifecycle::matches(
                c,
                actor,
                target(&c.commission.scope),
                Capability::Work,
                c.generation,
            )
        }))
}

pub fn may(
    granted: &[GrantView],
    bound: &[CommissionView],
    actor: &str,
    task: &str,
    capability: Capability,
) -> bool {
    let key = format!("task:{task}");
    let target = Some(key.as_str());
    let commissioned =
        |c: &CommissionView| super::lifecycle::matches(c, actor, target, capability, c.generation);
    actor == "commander"
        || !stands_in(granted, bound, actor)
            && (bound.iter().any(commissioned)
                || granted
                    .iter()
                    .any(|g| matches(g, actor, target, capability)))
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
    if barred(db, actor)? {
        return Ok(None);
    }
    if let Some(c) = super::lifecycle::all(db)?
        .iter()
        .find(|c| super::lifecycle::matches(c, actor, target, capability, c.generation))
    {
        return Ok(Some(Authority::Commission {
            id: c.commission.id.clone(),
            generation: c.generation,
        }));
    }
    Ok(grants(db)?
        .iter()
        .find(|g| matches(g, actor, target, capability))
        .map(|g| Authority::Grant {
            id: g.grant.id.clone(),
        }))
}

pub(crate) fn valid(
    db: &Connection,
    authority: &Authority,
    actor: &str,
    target: &str,
    capability: Capability,
) -> Result<bool> {
    if barred(db, actor)? {
        return Ok(false);
    }
    match authority {
        Authority::Commander => Ok(actor == "commander"),
        Authority::Grant { id } => Ok(grants(db)?
            .iter()
            .any(|g| g.grant.id == *id && matches(g, actor, Some(target), capability))),
        Authority::Commission { id, generation } => {
            Ok(super::lifecycle::all(db)?.iter().any(|c| {
                c.commission.id == *id
                    && super::lifecycle::matches(c, actor, Some(target), capability, *generation)
            }))
        }
    }
}

pub fn execute(
    db: &Connection,
    root: &std::path::Path,
    request: &Request,
    at: &str,
) -> Result<serde_json::Value> {
    match &request.command {
        Command::Grant {
            session,
            scope,
            capabilities,
            source,
            reason,
        } => {
            super::session_list::load_session(db, session)?;
            nonblank(reason, "Grant rationale")?;
            if capabilities.is_empty() {
                return Err("A grant must name its capabilities".into());
            }
            super::lifecycle::refuse_stand_in(capabilities)?;
            super::lifecycle::validate_scope(db, scope)?;
            journal::intent::preserved(db, root, source)?;
            let grant = Grant {
                id: request.key.clone(),
                issuer: request.actor.clone(),
                acting: request.acting.clone(),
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
        Command::Revoke { grant, reason, .. } => {
            nonblank(reason, "Revocation rationale")?;
            let changed = db.execute("UPDATE workspace_grants SET revoked_at=?2,revocation_reason=?3 WHERE id=?1 AND revoked_at IS NULL", params![grant,at,reason])?;
            if changed != 1 {
                return Err("Grant is absent or already revoked".into());
            }
            let session: String = db.query_row(
                "SELECT session FROM workspace_grants WHERE id=?1",
                [grant],
                |row| row.get(0),
            )?;
            super::lifecycle::retire_if_ended(db, &session)?;
            Ok(serde_json::json!({"grant":grant,"revoked_at":at,"reason":reason}))
        }
        _ => Err("A grant operation is required".into()),
    }
}

/// Registers a session under its own name and the provider session that runs it.
pub fn register(
    db: &Connection,
    session: &str,
    engine: &str,
    provider_session: &str,
    label: &str,
    at: &str,
) -> Result<serde_json::Value> {
    journal::store::validate_key(session)?;
    if generated::reserved(session) {
        return Err("Session identity is reserved".into());
    }
    if !ac_agents::provider::generated::provider_kind(engine) {
        return Err("Provider kind must be a lowercase ASCII identifier of 1 to 64 bytes".into());
    }
    nonblank(provider_session, "Provider session")?;
    nonblank(label, "Session label")?;
    let document = serde_json::json!({"id":session,"engine":engine,"provider_session":provider_session,"label":label,"registered_at":at});
    db.execute(
        "INSERT INTO workspace_sessions(id,document) VALUES (?1,?2)",
        params![session, document.to_string()],
    )?;
    Ok(document)
}

#[cfg(test)]
#[path = "authority_tests.rs"]
mod tests;
