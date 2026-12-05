use super::{
    Result,
    generated::{self, Facts},
    store,
    types::*,
    wiki,
};
use crate::{
    conversations::Event,
    journal::{self, Command as JournalCommand, Request as JournalRequest, Source, types::Task},
    storage,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::path::Path;

pub fn execute(db: &Connection, root: &Path, request: &Request, at: &str) -> Result<Value> {
    if request.key.len() > 96 {
        return Err("Workspace request keys must be at most 96 bytes".into());
    }
    let assigned: Option<String> = match request.command.task() {
        Some(task) => db
            .query_row(
                "SELECT session FROM workspace_threads WHERE task = ?1",
                [task],
                |row| row.get(0),
            )
            .optional()?,
        None => None,
    };
    let session = store::load_session(db, &request.actor).is_ok();
    let commander = request.actor == "commander";
    let owns = assigned.as_deref() == Some(&request.actor);
    let mut facts = Facts {
        controller: request.actor == "controller",
        commander,
        session,
        assigned: owns,
        participant: commander || owns,
        ..Facts::default()
    };
    wiki::authority(db, request, &mut facts)?;
    if !generated::allowed(request.command.action(), facts) {
        return Err(
            "The actor does not have authority for this workspace operation or assignment".into(),
        );
    }
    if request.command.task().is_some() && assigned.is_none() {
        return Err("No workspace thread for this task".into());
    }
    let key = format!("ws-{}", request.key);
    let run = |suffix: &str, command: JournalCommand| -> Result<Value> {
        Ok(serde_json::to_value(journal::store::apply_in(
            db,
            root,
            &JournalRequest {
                key: format!("{key}{suffix}"),
                actor: request.actor.clone(),
                command,
            },
        )?)?)
    };
    match &request.command {
        Command::Propose { .. } | Command::Publish { .. } => wiki::execute(db, request, at),
        Command::Register {
            session,
            engine,
            provider_session,
            label,
        } => {
            journal::store::validate_key(session)?;
            if ["controller", "commander"].contains(&session.as_str()) {
                return Err("Session identity is reserved".into());
            }
            nonblank(provider_session, "Provider session")?;
            nonblank(label, "Session label")?;
            let document = json!({"id":session,"engine":engine,"provider_session":provider_session,"label":label,"registered_at":at});
            db.execute(
                "INSERT INTO workspace_sessions(id,document) VALUES (?1,?2)",
                params![session, document.to_string()],
            )?;
            Ok(document)
        }
        Command::Open {
            title,
            body,
            requirements,
            session,
        } => {
            store::load_session(db, session)?;
            nonblank(title, "Title")?;
            nonblank(requirements, "Requirements")?;
            let task = format!("{key}-task");
            let source = append_comment(db, request, &task, body, at)?;
            run(
                "-mission",
                JournalCommand::Mission {
                    title: title.clone(),
                    intent: requirements.clone(),
                    source,
                },
            )?;
            let result = run(
                "-task",
                JournalCommand::Task {
                    mission: format!("{key}-mission"),
                    mission_revision: 1,
                    title: title.clone(),
                    requirements: requirements.clone(),
                    consumer: "commander".into(),
                    authority: "The commander requested this work and retains consumer assessment."
                        .into(),
                    reference: None,
                },
            )?;
            db.execute(
                "INSERT INTO workspace_threads(task,session) VALUES (?1,?2)",
                params![task, session],
            )?;
            Ok(result)
        }
        Command::Comment { task, body } => {
            append_comment(db, request, task, body, at)?;
            Ok(json!({"task":task,"comment":request.key}))
        }
        Command::Acknowledge { task, comment } => {
            let exists: bool = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM workspace_comments WHERE id=?1 AND task=?2)",
                params![comment, task],
                |row| row.get(0),
            )?;
            if !exists {
                return Err("Acknowledgement must identify a comment in this task".into());
            }
            db.execute("INSERT INTO workspace_acknowledgements(session,comment,recorded_at) VALUES (?1,?2,?3) ON CONFLICT DO NOTHING",params![request.actor,comment,at])?;
            Ok(json!({"task":task,"comment":comment,"acknowledged_by":request.actor}))
        }
        Command::Take { task, expected } => run(
            "",
            JournalCommand::Claim {
                task: task.clone(),
                expected: *expected,
            },
        ),
        Command::Report {
            task,
            expected,
            sortie,
            summary,
            evidence,
        } => run(
            "",
            JournalCommand::Report {
                task: task.clone(),
                expected: *expected,
                sortie: sortie.clone(),
                summary: summary.clone(),
                evidence: evidence.clone(),
            },
        ),
        Command::Wait {
            task,
            expected,
            sortie,
            reason,
            resume_when,
            uncertain,
        } => run(
            "",
            JournalCommand::Wait {
                task: task.clone(),
                expected: *expected,
                sortie: sortie.clone(),
                reason: reason.clone(),
                resume_when: resume_when.clone(),
                uncertain: *uncertain,
            },
        ),
        Command::Assess {
            task,
            expected,
            report,
            verdict,
            summary,
            evidence,
        } => run(
            "",
            JournalCommand::Assess {
                task: task.clone(),
                expected: *expected,
                report: report.clone(),
                verdict: *verdict,
                summary: summary.clone(),
                evidence: evidence.clone(),
            },
        ),
        Command::Cancel {
            task,
            expected,
            reason,
        } => run(
            "",
            JournalCommand::Cancel {
                task: task.clone(),
                expected: *expected,
                reason: reason.clone(),
            },
        ),
        Command::Revise {
            task,
            expected,
            title,
            requirements,
            reason,
        } => run("", revision(task, *expected, title, requirements, reason)),
        Command::Assign {
            task,
            expected,
            session,
            reason,
        } => {
            store::load_session(db, session)?;
            let current: Task =
                journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", task)?;
            let revision = current.requirements();
            let result = run(
                "",
                self::revision(
                    task,
                    *expected,
                    &revision.title,
                    &revision.requirements,
                    reason,
                ),
            )?;
            db.execute(
                "UPDATE workspace_threads SET session=?2 WHERE task=?1",
                params![task, session],
            )?;
            Ok(result)
        }
    }
}

fn revision(
    task: &str,
    expected: journal::Expected,
    title: &str,
    requirements: &str,
    reason: &str,
) -> JournalCommand {
    JournalCommand::Revise {
        task: task.into(),
        expected,
        title: title.into(),
        requirements: requirements.into(),
        consumer: "commander".into(),
        authority: "The commander retains consumer assessment for the current requirements.".into(),
        reason: reason.into(),
    }
}

pub(super) fn nonblank(value: &str, field: &str) -> Result<()> {
    if value.trim().is_empty() || value.len() > 65536 {
        return Err(format!("{field} must contain 1 to 65536 bytes of nonblank text").into());
    }
    Ok(())
}

fn append_comment(
    db: &Connection,
    request: &Request,
    task: &str,
    body: &str,
    at: &str,
) -> Result<Source> {
    nonblank(body, "Message")?;
    let event = Event {
        id: request.key.clone(),
        timestamp: at.into(),
        kind: "message".into(),
        role: if request.actor == "commander" {
            "user"
        } else {
            "assistant"
        }
        .into(),
        origin: "ac.workspace".into(),
        content: vec![json!({"type":"text","text":body})],
        record: json!({"provider":"ac.workspace","actor":request.actor,"parent":task,"body":body}),
    };
    let encoded = serde_json::to_string(&event)?;
    let digest = storage::digest(encoded.as_bytes());
    db.execute("INSERT INTO workspace_comments(id,task,actor,body,recorded_at,source,digest) VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![request.key,task,request.actor,body,at,encoded,digest])?;
    Ok(Source {
        session: "ac.workspace".into(),
        event: request.key.clone(),
        snapshot: digest,
    })
}
