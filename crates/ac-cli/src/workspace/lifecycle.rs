use super::{Result, generated, operations::nonblank, types::*};
use crate::journal;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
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

/// Who held the main role and who holds it now, as the bind history records it. Only an actual
/// binding establishes a tenure.
#[derive(Default)]
pub struct Mains {
    pub(crate) held: std::collections::HashSet<String>,
    pub live: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct NamedSession {
    #[serde(flatten)]
    pub session: super::types::Session,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl Mains {
    pub fn read(db: &Connection) -> Result<Self> {
        super::delivery::main_history::ensure_binds(db)?;
        let mut mains = Self::default();
        let mut stmt = db.prepare("SELECT session, moves FROM main_binds")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let session: String = row.get(0)?;
            if row.get::<_, i64>(1)? == 0 {
                mains.live = Some(session.clone());
            }
            mains.held.insert(session);
        }
        Ok(mains)
    }

    pub fn held(&self, session: &str) -> bool {
        self.held.contains(session)
    }

    pub fn named(&self, sessions: Vec<super::types::Session>) -> Vec<NamedSession> {
        let name = |s: &super::types::Session| {
            if self.live.as_ref() == Some(&s.id) {
                "main".to_owned()
            } else if self.held(&s.id) {
                "former main".to_owned()
            } else {
                let (first, rest) = s.engine.split_at_checked(1).unwrap_or(("", &s.engine));
                format!("{}{rest} worker", first.to_uppercase())
            }
        };
        let shown = |s: &super::types::Session| {
            if s.label == s.id {
                name(s)
            } else {
                s.label.clone()
            }
        };
        let mut sharing = std::collections::HashMap::<String, usize>::new();
        for session in &sessions {
            *sharing.entry(shown(session)).or_default() += 1;
        }
        sessions
            .into_iter()
            .map(|session| {
                let shown = shown(&session);
                let name = if sharing[&shown] > 1 {
                    Some(format!("{shown} ({})", session.id))
                } else {
                    (session.label == session.id).then_some(shown)
                };
                NamedSession { name, session }
            })
            .collect()
    }

    /// The session a task's latest report waits on (Lean `shownJudge`).
    pub fn judge(&self, task: &journal::types::Task) -> String {
        let latest = |r: &&journal::types::Report| Some(&r.id) == task.latest_report.as_ref();
        let reporter = task.reports.iter().rev().find(latest);
        self.shown(
            &task.requirements().consumer,
            reporter.map(|r| r.actor.as_str()),
        )
    }

    /// As `judge`, from the named consumer and the session that delivered the latest report.
    pub fn shown(&self, named: &str, reporter: Option<&str>) -> String {
        let own = reporter.is_some() && reporter == self.live.as_deref();
        generated::shown_judge(named, self.held(named), own, &self.live)
    }

    /// Whether a recorded assessment by `judge` came from the seat of `named` (Lean `seated`).
    pub fn seated(&self, judge: &str, named: &str) -> bool {
        generated::seated(judge == named, self.held(named), self.held(judge))
    }

    pub fn may_judge(&self, session: &str, task: &journal::types::Task) -> bool {
        let latest = |r: &&journal::types::Report| Some(&r.id) == task.latest_report.as_ref();
        let reporter = task.reports.iter().rev().find(latest);
        self.judges(
            session,
            &task.requirements().consumer,
            reporter.map(|r| r.actor.as_str()),
        )
    }

    /// Whether `actor` may assess `report` of a task that names `named` (Lean `judges`).
    pub fn judges(&self, actor: &str, named: &str, reporter: Option<&str>) -> bool {
        generated::judges(
            actor == named,
            self.held(named),
            self.live.as_deref() == Some(actor),
            reporter == Some(actor),
        )
    }
}

/// Records a journal command. For an assessment the judging seat follows the main role (Lean
/// `judges`) and the journal records the actor that assessed; a task that cannot be read is left
/// to the journal's own refusal.
pub fn record(
    db: &Connection,
    root: &Path,
    request: &journal::Request,
) -> Result<journal::Receipt> {
    let mut judges = None;
    if let journal::Command::Assess {
        task,
        report,
        verdict,
        ..
    } = &request.command
        && let Ok(task) = journal::store::load::<journal::types::Task>(
            db,
            "SELECT document FROM tasks WHERE id=?1",
            task,
        )
    {
        let reporter = task.reports.iter().find(|r| &r.id == report);
        judges = Some(Mains::read(db)?.judges(
            &request.actor,
            &task.requirements().consumer,
            reporter.map(|r| r.actor.as_str()),
        ));
        if judges == Some(true)
            && *verdict == journal::types::Verdict::Accept
            && task.latest_report.as_ref() == Some(report)
            && let Some(key) = report.strip_prefix("ws-")
            && db
                .prepare_cached(
                    "SELECT 1 FROM workspace_requests r
                 JOIN workspace_message_outcomes o ON o.kind='work' AND o.reference=?1
                 JOIN workspace_amendments a ON a.comment=o.source
                 JOIN workspace_requests correction ON correction.key=a.id
                 WHERE r.key=?2 AND correction.sequence>r.sequence",
                )?
                .exists(params![task.id, key])?
        {
            return Err("A linked request changed after this report. Read the correction and request a current report before accepting.".into());
        }
    }
    journal::store::apply_seated(db, root, request, judges)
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
            super::authority::refuse_stand_in(capabilities)?;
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
            let routed = db.execute("UPDATE workspace_threads SET session=?1,generation=generation+1 WHERE route_role='main'",[session])?;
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
            db.execute("UPDATE workspace_threads SET session=NULL,generation=generation+1 WHERE route_role='main'",[])?;
            let session: Option<String> = db.query_row(
                "SELECT session FROM workspace_commissions WHERE id=?1",
                [commission],
                |row| row.get(0),
            )?;
            if let Some(session) = session {
                super::authority::retire_if_ended(db, &session)?;
            }
            Ok(json!({"commission":commission,"revoked_at":at,"reason":reason}))
        }
        _ => Err("A lifecycle operation is required".into()),
    }
}
