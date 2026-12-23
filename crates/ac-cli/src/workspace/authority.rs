use super::{Result, generated, types::*};
use crate::journal;
use rusqlite::{Connection, params};
use std::path::Path;

pub(crate) fn decision_authority(db: &Connection, request: &Request) -> Result<Option<Authority>> {
    let Some(capability) = generated::action_capability(request.command.action()) else {
        return Ok((request.actor == "commander").then_some(Authority::Commander));
    };
    find(
        db,
        &request.actor,
        super::operations::support::target_key(db, request)?.as_deref(),
        capability,
    )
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
        scope_matches(&grant.grant.scope, target),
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

pub fn barred(db: &Connection, actor: &str) -> Result<bool> {
    let granted = views(db, "WHERE document LIKE '%\"stand_in\"%'", [])?;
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
    super::store::load_session(db, name).is_ok() && matches!(barred(db, name), Ok(false))
}

pub fn refuse_stand_in(capabilities: &[Capability]) -> Result<()> {
    if capabilities.contains(&Capability::StandIn) {
        return Err("This build has no officer stand-in and cannot grant `stand_in`".into());
    }
    Ok(())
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

pub fn scope_matches(scope: &Scope, target: Option<&str>) -> bool {
    match scope {
        Scope::Company => true,
        Scope::Target { key } => target == Some(key.as_str()),
    }
}

pub fn validate_scope(db: &Connection, scope: &Scope) -> Result<()> {
    if let Scope::Target { key } = scope {
        let exists: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM workspace_threads WHERE target_key=?1)",
            [key],
            |r| r.get(0),
        )?;
        if !exists {
            return Err("Authority scope must identify an existing stable target".into());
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
pub(super) fn any_work(db: &Connection, actor: &str) -> Result<bool> {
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

pub(super) fn may(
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

pub fn valid(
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

pub(super) fn retire_if_ended(db: &Connection, session: &str) -> Result<()> {
    let grant = grants(db)?
        .iter()
        .any(|g| g.revoked_at.is_none() && g.grant.session == session);
    let commission = super::lifecycle::all(db)?
        .iter()
        .any(|c| c.revoked_at.is_none() && c.session.as_deref() == Some(session));
    if grant || commission {
        return Ok(());
    }
    if let Ok(record) = super::store::load_session(db, session) {
        super::reply_config::retire_session(&record.provider_session);
    }
    Ok(())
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
            refuse_stand_in(capabilities)?;
            validate_scope(db, scope)?;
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
        Command::Revoke {
            grant,
            reason,
            cancelled_peer,
        } => {
            if let Some(name) = cancelled_peer {
                super::worker::machines::retire::check_recall(db, root, name, grant)?;
            }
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
            retire_if_ended(db, &session)?;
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
    if !super::provider::generated::provider_kind(engine) {
        return Err("Provider kind must be a lowercase ASCII identifier of 1 to 64 bytes".into());
    }
    super::operations::nonblank(provider_session, "Provider session")?;
    super::operations::nonblank(label, "Session label")?;
    let document = serde_json::json!({"id":session,"engine":engine,"provider_session":provider_session,"label":label,"registered_at":at});
    db.execute(
        "INSERT INTO workspace_sessions(id,document) VALUES (?1,?2)",
        params![session, document.to_string()],
    )?;
    Ok(document)
}
