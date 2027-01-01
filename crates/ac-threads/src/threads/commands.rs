mod replay;
use super::{
    Result, amendments,
    authority::{self, find},
    conversation, drafts, duty,
    generated::{self, Facts},
    lifecycle, messages, owed, promise_outcomes, promises, readings, repositories, terminal,
    types::*,
    wiki, wip,
};
use crate::journal;
pub use replay::replay;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::path::Path;

pub struct Opening<'a> {
    pub request: &'a Request,
    pub at: String,
    encoded: &'a str,
    authority: Option<Authority>,
}

pub struct Asked<'a> {
    pub assigned: Option<String>,
    opening: Opening<'a>,
    facts: Facts,
}

pub struct Admitted<'a>(Opening<'a>);

pub struct Settled<'a> {
    pub result: Value,
    opening: Opening<'a>,
}

pub fn open<'a>(db: &Connection, request: &'a Request, encoded: &'a str) -> Result<Opening<'a>> {
    if request.key.starts_with(terminal::COPIED) {
        return Err("Request keys starting with terminal- name copied terminal words".into());
    }
    let at = journal::store::now(db)?;
    drafts::leave(db, request)?;
    Ok(Opening {
        request,
        at,
        encoded,
        authority: authority::decision_authority(db, request)?,
    })
}

pub fn ask<'a>(db: &Connection, opening: Opening<'a>) -> Result<Asked<'a>> {
    let request = opening.request;
    if request.key.len() > 96 {
        return Err("Workspace request keys must be at most 96 bytes".into());
    }
    if !duty::generated::key_allowed(&request.actor, &request.key) {
        return Err(
            "Request keys beginning with duty- are reserved for each author's own occurrence posts"
                .into(),
        );
    }
    let target = authority::target_key(db, request)?;
    let registered = |name: &str| authority::registered(db, name);
    let session = generated::session_actor(&request.actor, registered(&request.actor));
    let commander = request.actor == "commander";
    let administrator = commander || request.actor == "administration";
    authority::acting(request, &registered)?;
    let route = "SELECT session FROM workspace_threads WHERE id=?1";
    let thread = request.command.thread();
    let assigned = thread.map(|id| db.query_row(route, [id], |row| row.get(0)));
    let assigned: Option<String> = assigned.transpose()?.flatten();
    let has = |capability| -> Result<bool> {
        let found = find(db, &request.actor, target.as_deref(), capability)?;
        Ok((commander || session) && found.is_some())
    };
    let routed = assigned.as_deref().is_none_or(|id| id == request.actor);
    let work = has(Capability::Work)?;
    let manage = has(Capability::Manage)?;
    let owns = thread
        .map(|id| -> Result<bool> {
            let Some(task) = super::subject_task(db, id)? else {
                return Ok(false);
            };
            let phase = task.state.phase;
            let current = task.current_sortie.as_ref();
            Ok(!matches!(
                phase,
                journal::generated::Phase::Ready
                    | journal::generated::Phase::Accepted
                    | journal::generated::Phase::Cancelled
            ) && task
                .sorties
                .iter()
                .any(|s| Some(&s.id) == current && s.owner == request.actor))
        })
        .transpose()?
        .unwrap_or(false);
    let owns = owns
        && match &request.command {
            Command::Question { affects, .. } => {
                affects.iter().all(|item| Some(item.key()) == target)
            }
            _ => true,
        };
    let (replaced_own_author, replaced_own_scope) = match &request.command {
        Command::Question {
            thread: asked,
            supersedes,
            ..
        } => match conversation::replacement_target(db, asked, supersedes.as_deref())? {
            Some(replaced) => (
                replaced.actor == request.actor,
                replaced
                    .affects
                    .iter()
                    .all(|item| Some(item.key()) == target),
            ),
            None => (true, true),
        },
        _ => (true, true),
    };
    let facts = Facts {
        authenticated: administrator || session,
        commander,
        administrator,
        session,
        participant: commander || session,
        create: has(Capability::Create)?,
        work,
        manage,
        assess: has(Capability::Assess)?,
        publish: has(Capability::Publish)?,
        routed,
        questioner: generated::question_allowed(
            manage,
            work,
            owns,
            replaced_own_author,
            replaced_own_scope,
        ),
        ..Facts::default()
    };
    Ok(Asked {
        assigned,
        opening,
        facts,
    })
}

impl<'a> Asked<'a> {
    pub fn pickup(&mut self, main: bool, resume: Option<bool>, returned: bool) {
        self.facts.routed = resume.unwrap_or(self.facts.routed || main);
        self.facts.manage |= returned;
    }

    pub fn admit(mut self, db: &Connection) -> Result<Admitted<'a>> {
        let (request, facts) = (self.opening.request, &mut self.facts);
        wiki::authority(db, request, facts)?;
        lifecycle::authority(db, request, facts)?;
        facts.lifecycle &= facts.participant;
        conversation::authority(db, request, facts)?;
        amendments::authority(db, request, facts)?;
        promises::authority(db, request, facts)?;
        if !generated::allowed(request.command.action(), facts) {
            return Err("The authenticated actor lacks authority, routing or current evidence for this operation".into());
        }
        Ok(Admitted(self.opening))
    }
}

pub fn continues_goal(key: &str) -> bool {
    key.strip_prefix("next-").is_some_and(|digest| {
        digest.len() == 48 && digest.bytes().all(|byte| byte.is_ascii_hexdigit())
    })
}

pub fn needs_above() -> Result<Value> {
    Err("This command needs a check or a record above the conversations".into())
}

fn execute(
    db: &Connection,
    root: &Path,
    request: &Request,
    at: &str,
    above: impl FnOnce() -> Result<Value>,
) -> Result<Value> {
    match &request.command {
        Command::Commission { .. } | Command::RevokeCommission { .. } | Command::Bind { .. } => {
            lifecycle::execute(db, root, request, at)
        }
        Command::Work { .. } if !continues_goal(&request.key) => {
            conversation::execute(db, root, request, at)
        }
        Command::Interpret { .. }
        | Command::Frame { .. }
        | Command::WithdrawQuestion { .. }
        | Command::Reconcile { .. }
        | Command::ConcludeGoal { .. } => conversation::execute(db, root, request, at),
        Command::Grant { .. }
        | Command::Revoke {
            cancelled_peer: None,
            ..
        } => authority::execute(db, root, request, at),
        Command::Propose { .. }
        | Command::Review { .. }
        | Command::Dispose { .. }
        | Command::Publish { .. } => wiki::execute(db, request, at),
        Command::Register {
            session,
            engine,
            provider_session,
            label,
        } => authority::register(db, session, engine, provider_session, label, at),
        Command::Wip { .. } => wip::execute(db, request, at),
        Command::Discuss {
            target,
            follow_up: _,
            body,
            session,
            images,
            ..
        } => {
            super::validate_target(db, target)?;
            let thread = format!("ws-{}-thread", request.key);
            db.execute("INSERT INTO workspace_threads(id,target_key,target,revision,generation,session) VALUES (?1,?2,?3,1,1,?4)",params![thread,target.key(),serde_json::to_string(target)?,session])?;
            super::initial_route(db, &thread, session.as_deref())?;
            let images = images.as_deref().unwrap_or(&[]);
            messages::append_with_images(db, request, &thread, body, images, at)?;
            Ok(json!({"thread":thread}))
        }
        Command::Context {
            thread,
            revision,
            target,
            reason,
        } => super::context(db, request, thread, *revision, target, reason, at),
        Command::Hold { .. } => super::hold(db, request, at),
        Command::ReturnThread {
            peer_recall: None | Some(false),
            ..
        } => super::return_to_main(db, request),
        Command::PlaceGoal { .. } => repositories::placement::place(db, request),
        Command::Repository {
            slug,
            remote,
            reason,
        } => repositories::register(db, request, slug, remote, reason, at),
        Command::Observe { .. } => readings::observe(db, request, at),
        Command::Retract { .. } => readings::retract(db, request, at),
        Command::EndReporter { .. } => readings::end_reporter(db, request, at),
        Command::Amend { .. } => amendments::execute(db, request, at),
        Command::Comment { .. } => promises::comment(db, request, at),
        Command::Promise { .. }
        | Command::ResolvePromise { .. }
        | Command::RebindPromise { .. }
        | Command::MessageOutcome { .. } => promises::execute(db, request, at),
        Command::ResolveReply {
            thread,
            source,
            digest,
            reason,
        } => owed::resolve(db, request, thread, source, digest, reason),
        Command::Question { .. }
        | Command::Answer { .. }
        | Command::RecognizeAnswer { .. }
        | Command::Work { .. }
        | Command::Revoke { .. }
        | Command::ReturnThread { .. }
        | Command::Open { .. }
        | Command::Acknowledge { .. }
        | Command::Take { .. }
        | Command::Report { .. }
        | Command::Wait { .. }
        | Command::Assess { .. }
        | Command::Cancel { .. }
        | Command::Revise { .. }
        | Command::Assign { .. }
        | Command::Retro { .. }
        | Command::SeatLoop { .. } => above(),
    }
}

impl<'a> Admitted<'a> {
    pub fn run(
        self,
        db: &Connection,
        root: &Path,
        above: impl FnOnce() -> Result<Value>,
    ) -> Result<Settled<'a>> {
        let Opening { request, at, .. } = &self.0;
        let result = execute(db, root, request, at, above)?;
        promises::mark_overdue(db, at)?;
        let skip = match &request.command {
            Command::Promise { .. } => Some(request.key.as_str()),
            Command::RebindPromise { promise, .. } => Some(promise.as_str()),
            _ => None,
        };
        promise_outcomes::close_matching_outcomes(db, at, skip)?;
        Ok(Settled {
            result,
            opening: self.0,
        })
    }
}

impl Settled<'_> {
    pub fn record(self, db: &Connection, boundary: &str, origin: Option<&str>) -> Result<Value> {
        let Opening {
            request,
            at,
            encoded,
            authority,
        } = self.opening;
        let mut receipt = json!({"key":request.key,"actor":request.actor,"boundary":boundary,"authority":authority,"recorded_at":at,"result":self.result});
        if let Some(acting) = &request.acting {
            receipt["acting"] = json!(acting);
        }
        if let Some(origin) = origin {
            receipt["origin"] = json!(origin);
        }
        db.execute(
            "INSERT INTO workspace_requests(key,request,receipt) VALUES (?1,?2,?3)",
            params![request.key, encoded, receipt.to_string()],
        )?;
        Ok(receipt)
    }
}

#[cfg(test)]
mod tests;
