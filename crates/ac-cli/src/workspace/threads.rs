use super::{Result, types::*, wiki};
use crate::{
    journal::{
        self,
        types::{Mission, Task},
    },
    storage,
};
use rusqlite::{Connection, params};

pub fn target(db: &Connection, id: &str) -> Result<Target> {
    journal::store::load(db, "SELECT target FROM workspace_threads WHERE id=?1", id)
}
pub fn validate_target(db: &Connection, value: &Target) -> Result<()> {
    use super::operations::nonblank;
    match value {
        Target::Task { id } => {
            let _: Task = journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", id)?;
        }
        Target::Mission { id } => {
            let _: Mission =
                journal::store::load(db, "SELECT document FROM missions WHERE id=?1", id)?;
        }
        Target::Session { id } => {
            super::store::load_session(db, id)?;
        }
        Target::Main => (),
        Target::Document {
            id,
            reference,
            version,
            anchor,
        } => {
            journal::store::validate_key(id)?;
            nonblank(reference, "Document reference")?;
            nonblank(version, "Observed document version")?;
            if let Some(anchor) = anchor {
                nonblank(anchor, "Document anchor")?;
            }
        }
    }
    Ok(())
}
/// The conversation prefix and replies exclude controller-generated status notices.
pub(super) const MESSAGE: &str = "COALESCE(json_extract(c.source,'$.kind'),'message') NOT IN ('report_notice','wait_notice','landing_review')";

pub fn coverage(db: &Connection, thread: &str) -> Result<wiki::Coverage> {
    let entries: Vec<(String, String)> = db
        .prepare_cached(&format!("SELECT id,COALESCE((SELECT a.digest FROM workspace_amendments a WHERE a.comment=c.id ORDER BY a.sequence DESC LIMIT 1),digest) FROM workspace_comments c WHERE thread=?1 AND {MESSAGE} ORDER BY sequence"))?
        .query_map([thread], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(wiki::Coverage {
        last_message: entries.last().map(|(id, _)| id.clone()),
        count: entries.len() as u64,
        digest: storage::digest(serde_json::to_string(&(thread, &entries))?.as_bytes()),
    })
}
pub fn premise_eq(a: &wiki::Basis, b: &wiki::Basis) -> bool {
    a.previous == b.previous
        && a.mission_revision == b.mission_revision
        && a.task.as_ref().map(|t| t.expected.mission_revision)
            == b.task.as_ref().map(|t| t.expected.mission_revision)
}

pub fn subject_same(db: &Connection, thread: &str, basis: &wiki::Basis) -> Result<bool> {
    let Target::Task { id } = target(db, thread)? else {
        return Ok(true);
    };
    let Some(asked) = basis.task.as_ref() else {
        return Ok(false);
    };
    let task: Task = journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", &id)?;
    let Some(then) = task
        .revisions
        .iter()
        .find(|r| r.revision == asked.expected.revision)
    else {
        return Ok(false);
    };
    let now = task.requirements();
    Ok(then.requirements == now.requirements && then.consumer == now.consumer)
}

pub fn basis(db: &Connection, thread: &str) -> Result<wiki::Basis> {
    let revision: i64 = db.query_row(
        "SELECT revision FROM workspace_threads WHERE id=?1",
        [thread],
        |r| r.get(0),
    )?;
    let load = |id: &str| -> Result<u64> {
        let mission: Mission =
            journal::store::load(db, "SELECT document FROM missions WHERE id=?1", id)?;
        Ok(mission.current().revision)
    };
    basis_at(
        db,
        thread,
        (u64::try_from(revision)?, &target(db, thread)?),
        |id| {
            let task: Task =
                journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", id)?;
            Ok((task.basis(load(&task.mission)?), task.latest_report))
        },
        load,
    )
}

fn basis_at(
    db: &Connection,
    thread: &str,
    (context_revision, target): (u64, &Target),
    task: impl Fn(&str) -> Result<(journal::types::Expected, Option<String>)>,
    mission: impl Fn(&str) -> Result<u64>,
) -> Result<wiki::Basis> {
    let mut basis = wiki::Basis {
        context_revision,
        coverage: coverage(db, thread)?,
        previous: wiki::head(db, thread)?,
        task: None,
        mission_revision: None,
    };
    match target {
        Target::Task { id } => {
            let (expected, report) = task(id)?;
            basis.task = Some(wiki::TaskBasis { expected, report });
        }
        Target::Mission { id } => basis.mission_revision = Some(mission(id)?),
        _ => (),
    }
    Ok(basis)
}
pub fn outline(db: &Connection) -> Result<Vec<Thread>> {
    let holds: std::collections::HashMap<String, i64> = db
        .prepare("SELECT thread,seconds FROM workspace_holds")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    rows(
        db,
        None,
        |id| Ok(u64::try_from(holds.get(id).copied().unwrap_or(0))?),
        |_, _| Ok(ConversationBasis::default()),
    )
}

pub fn fill(db: &Connection, journal: &journal::Journal, threads: &mut [Thread]) -> Result<()> {
    let revisions: std::collections::HashMap<_, _> = journal
        .missions
        .iter()
        .map(|m| (m.id.as_str(), m.current().revision))
        .collect();
    let tasks: std::collections::HashMap<_, _> =
        journal.tasks.iter().map(|t| (t.id.as_str(), t)).collect();
    let mission = |id: &str| -> Result<u64> { Ok(*revisions.get(id).ok_or("Missing mission")?) };
    for thread in threads {
        let basis = basis_at(
            db,
            &thread.id,
            (thread.revision, &thread.target),
            |id| {
                let task = tasks.get(id).ok_or("Missing task")?;
                Ok((
                    task.basis(mission(&task.mission)?),
                    task.latest_report.clone(),
                ))
            },
            mission,
        )?;
        thread.context = ConversationBasis {
            coverage: basis.coverage.clone(),
            basis,
        };
    }
    Ok(())
}

pub fn all(db: &Connection) -> Result<Vec<Thread>> {
    read(db, |id, _| based(db, id))
}

pub fn some(db: &Connection, ids: &[String]) -> Result<Vec<Thread>> {
    rows(db, Some(ids), |id| held(db, id), |id, _| based(db, id))
}

fn based(db: &Connection, id: &str) -> Result<ConversationBasis> {
    let basis = basis(db, id)?;
    Ok(ConversationBasis {
        coverage: basis.coverage.clone(),
        basis,
    })
}

/// Routing and holds are shared. Only a conversation view needs message coverage and wiki heads.
pub fn read<C>(
    db: &Connection,
    context: impl Fn(&str, &Target) -> Result<C>,
) -> Result<Vec<Thread<C>>> {
    rows(db, None, |id| held(db, id), context)
}

fn rows<C>(
    db: &Connection,
    only: Option<&[String]>,
    held: impl Fn(&str) -> Result<u64>,
    context: impl Fn(&str, &Target) -> Result<C>,
) -> Result<Vec<Thread<C>>> {
    let only = only.map(serde_json::to_string).transpose()?;
    let rows = db
        .prepare(
            "SELECT id,target,revision,generation,session,route_role FROM workspace_threads
             WHERE ?1 IS NULL OR id IN (SELECT value FROM json_each(?1)) ORDER BY rowid",
        )?
        .query_map([only], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, Option<String>>(5)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.into_iter()
        .map(|(id, target, revision, generation, session, route_role)| {
            let target = serde_json::from_str(&target)?;
            let hold_seconds = held(&id)?;
            Ok(Thread {
                context: context(&id, &target)?,
                id,
                target,
                revision: u64::try_from(revision)?,
                generation: u64::try_from(generation)?,
                session,
                route_role,
                hold_seconds,
            })
        })
        .collect()
}
pub fn route(db: &Connection, thread: &str, session: Option<&str>) -> Result<()> {
    if let Some(id) = session {
        super::store::load_session(db, id)?;
    }
    db.execute(
        "UPDATE workspace_threads SET session=?2,route_role=NULL,generation=generation+1 WHERE id=?1",
        params![thread, session],
    )?;
    Ok(())
}
fn running(db: &Connection, thread: &str, session: &str) -> Result<bool> {
    let Target::Task { id } = target(db, thread)? else {
        return Ok(false);
    };
    let task: Task = journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", &id)?;
    Ok(task.state.phase == journal::generated::Phase::Running
        && task
            .sorties
            .iter()
            .any(|s| task.current_sortie.as_ref() == Some(&s.id) && s.owner == session))
}

/// Returns the observed route to main without revising the task or invalidating its report.
pub fn return_to_main(
    db: &Connection,
    root: &std::path::Path,
    request: &Request,
) -> Result<serde_json::Value> {
    let Command::ReturnThread {
        thread,
        session,
        generation,
        peer_recall,
    } = &request.command
    else {
        return Err("A conversation return is required".into());
    };
    let generation = *generation;
    if *peer_recall == Some(true) {
        super::worker::machines::retire::check_return(db, root, session, thread)?;
    }
    let main = super::lifecycle::main_session(db)?;
    let (current_session, current_generation): (Option<String>, i64) = db.query_row(
        "SELECT session,generation FROM workspace_threads WHERE id=?1",
        [thread],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let own_running = request.actor == *session && running(db, thread, session)?;
    if !super::generated::return_route(
        current_session.as_deref() == Some(session),
        u64::try_from(current_generation)? == generation,
        own_running,
    ) {
        return Err(if own_running {
            "This session is running the task; report or wait before returning its conversation"
        } else {
            "Conversation route changed; read it before returning it"
        }
        .into());
    }
    db.execute(
        "INSERT OR IGNORE INTO workspace_returns(thread,session,through_sequence) SELECT id,session,COALESCE((SELECT MAX(sequence) FROM workspace_comments WHERE thread=?1),0) FROM workspace_threads WHERE id=?1 AND generation=?2 AND session=?3",
        params![thread, i64::try_from(generation)?, session],
    )?;
    let changed = db.execute(
        "UPDATE workspace_threads SET session=?4,route_role='main',generation=generation+1 WHERE id=?1 AND generation=?2 AND session=?3",
        params![thread, i64::try_from(generation)?, session, main],
    )?;
    if changed != 1 {
        return Err("Conversation route changed; read it before returning it".into());
    }
    Ok(serde_json::json!({"thread":thread,"session":main,"generation":generation+1}))
}

pub fn initial_route(db: &Connection, thread: &str, session: Option<&str>) -> Result<()> {
    let target = self::target(db, thread)?;
    let explicit = session.map(String::from).or({
        if let Target::Session { id } = target {
            Some(id)
        } else {
            None
        }
    });
    let role = explicit.is_none().then_some("main");
    let receiver = if explicit.is_some() {
        explicit
    } else {
        super::lifecycle::main_session(db)?
    };
    if let Some(id) = &receiver {
        super::store::load_session(db, id)?;
    }
    db.execute(
        "UPDATE workspace_threads SET session=?2,route_role=?3 WHERE id=?1",
        params![thread, receiver, role],
    )?;
    Ok(())
}
pub fn context(
    db: &Connection,
    request: &Request,
    thread: &str,
    revision: u64,
    target: &Target,
    reason: &str,
    at: &str,
) -> Result<serde_json::Value> {
    super::operations::nonblank(reason, "Context change reason")?;
    validate_target(db, target)?;
    let previous = self::target(db, thread)?;
    if previous.key() != target.key() {
        return Err("A context change must preserve the stable target".into());
    }
    let changed = db.execute(
        "UPDATE workspace_threads SET target=?3,revision=revision+1 WHERE id=?1 AND revision=?2",
        params![
            thread,
            i64::try_from(revision)?,
            serde_json::to_string(target)?
        ],
    )?;
    if changed != 1 {
        return Err("Context revision changed; read it before revising".into());
    }
    let record = serde_json::json!({"previous":previous,"target":target,"actor":request.actor,"reason":reason,"recorded_at":at});
    db.execute(
        "INSERT INTO workspace_contexts(thread,revision,document) VALUES (?1,?2,?3)",
        params![thread, i64::try_from(revision + 1)?, record.to_string()],
    )?;
    Ok(record)
}

/// Sets how long automated input waits in a conversation before it may start a turn. The route
/// generation is untouched, so a delivery in flight and a successor's binding are unaffected.
pub fn hold(
    db: &Connection,
    request: &super::types::Request,
    at: &str,
) -> Result<serde_json::Value> {
    let super::generated::Command::Hold {
        thread,
        seconds,
        reason,
    } = &request.command
    else {
        return Err("Not a hold request".into());
    };
    let seconds = *seconds;
    super::operations::nonblank(reason, "Hold reason")?;
    self::target(db, thread)?;
    if seconds > 86400 {
        return Err("A hold is at most 86400 seconds".into());
    }
    let record = serde_json::json!({"thread":thread,"seconds":seconds,"previous":held(db, thread)?,"actor":request.actor,"reason":reason,"recorded_at":at});
    if seconds == 0 {
        db.execute("DELETE FROM workspace_holds WHERE thread=?1", [thread])?;
    } else {
        db.execute(
            "INSERT INTO workspace_holds(thread,seconds,document) VALUES (?1,?2,?3) ON CONFLICT(thread) DO UPDATE SET seconds=excluded.seconds,document=excluded.document",
            params![thread, i64::try_from(seconds)?, record.to_string()],
        )?;
    }
    Ok(record)
}

/// The task whose own conversation this is. A thread hold there keeps ready work out of pickup
/// for the pool, the seat, the goal rows and the three-hour check alike.
pub fn own_task<C>(thread: &Thread<C>) -> Option<&str> {
    match &thread.target {
        Target::Task { id } if *id == thread.id => Some(id),
        _ => None,
    }
}

pub fn task_held<C>(threads: &[Thread<C>], task: &str) -> bool {
    threads
        .iter()
        .any(|t| own_task(t) == Some(task) && t.hold_seconds > 0)
}

pub fn held(db: &Connection, thread: &str) -> Result<u64> {
    use rusqlite::OptionalExtension;
    let seconds: Option<i64> = db
        .query_row(
            "SELECT seconds FROM workspace_holds WHERE thread=?1",
            [thread],
            |r| r.get(0),
        )
        .optional()?;
    Ok(u64::try_from(seconds.unwrap_or(0))?)
}

/// The hold grounds and releaser recorded with one thread hold, when one is set:
/// the hold request's reason and actor from the stored document.
pub fn hold_detail(db: &Connection, thread: &str) -> Result<Option<(String, String)>> {
    use rusqlite::OptionalExtension;
    let document: Option<String> = db
        .query_row(
            "SELECT document FROM workspace_holds WHERE thread=?1",
            [thread],
            |r| r.get(0),
        )
        .optional()?;
    let Some(document) = document else {
        return Ok(None);
    };
    let value: serde_json::Value = serde_json::from_str(&document)
        .map_err(|_| format!("Hold record for {thread} is not JSON"))?;
    let reason = value
        .get("reason")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("기록 없음")
        .to_owned();
    let actor = value
        .get("actor")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("기록 없음")
        .to_owned();
    Ok(Some((reason, actor)))
}
