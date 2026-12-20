use super::super::{
    Result,
    board::generated::Asking,
    delivery::action_check,
    types::{Question, Target},
};
use crate::{journal, storage};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::path::Path;

/// A commander question's reference to one vault entry; the value itself is never stored.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct QuestionSecret {
    pub slug: String,
    pub destination: String,
    pub name: String,
}

pub(in crate::workspace) fn is_zero(count: &u32) -> bool {
    *count == 0
}

fn refused_fields(secret: &QuestionSecret, fields: &[&str]) -> Result<()> {
    let value = super::secret_value(&secret.slug, &secret.destination, &secret.name)?;
    if !value.is_empty() && fields.iter().any(|field| field.contains(&value)) {
        return Err("Do not paste the vault secret value into a question; reference the vault entry with --secret".into());
    }
    Ok(())
}

pub(in crate::workspace) fn validate_question(
    secret: Option<&QuestionSecret>,
    respondent: &str,
    body: &str,
    options: &[String],
    steps: &[String],
    grounds: &str,
    evidence: &str,
) -> Result<()> {
    if respondent == "commander" && action_check::reserved_for_main(&format!("{body}\n{grounds}")) {
        return Err("Main decides routine review and installation itself under Who decides; a commander question must ask a commander-only action or choice".into());
    }
    let Some(secret) = secret else {
        return Ok(());
    };
    if respondent != "commander" {
        return Err("A vault secret reference is only for a commander question".into());
    }
    let fields: Vec<&str> = std::iter::once(body)
        .chain(options.iter().map(String::as_str))
        .chain(steps.iter().map(String::as_str))
        .chain([grounds, evidence])
        .collect();
    refused_fields(secret, &fields)
}

pub(in crate::workspace) fn reject_known_leaks_many(
    db: &Connection,
    fields: &[&str],
) -> Result<()> {
    for field in fields {
        reject_known_leaks(db, field)?;
    }
    Ok(())
}

pub(in crate::workspace) fn reject_known_leaks(db: &Connection, text: &str) -> Result<()> {
    if text.is_empty() {
        return Ok(());
    }
    let ids = db
        .prepare("SELECT id FROM workspace_questions WHERE json_extract(document,'$.secret') IS NOT NULL ORDER BY sequence")?
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for id in ids {
        let q: Question = journal::store::load(
            db,
            "SELECT document FROM workspace_questions WHERE id=?1",
            &id,
        )?;
        if let Some(secret) = q.secret
            && let Ok(value) = super::secret_value(&secret.slug, &secret.destination, &secret.name)
            && !value.is_empty()
            && text.contains(&value)
        {
            return Err(
                "Text contains a referenced vault secret; use the secret reference instead".into(),
            );
        }
    }
    Ok(())
}

/// One step of a commander's vault reveal: the ordinary one-time issue, an explicit recovery of an
/// issued value whose display the browser never confirmed, or that confirmation itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in crate::workspace) enum Step {
    #[default]
    Reveal,
    Recover,
    Shown,
}

/// A refusal that says where the reveal stands, so a card holding an older snapshot can switch.
#[derive(Debug)]
pub(in crate::workspace) struct Refused {
    pub message: &'static str,
    pub reveal: &'static str,
}
impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message)
    }
}
impl std::error::Error for Refused {}

/// Issued is not shown: a response lost after commit leaves the value recoverable until the
/// commander confirms holding it. Recovery is counted, never capped, and closes with the question.
pub(in crate::workspace) fn reveal(
    root: &Path,
    actor: &str,
    question_id: &str,
    step: Step,
) -> Result<Value> {
    if actor != "commander" {
        return Err("Only the commander can reveal a secret".into());
    }
    journal::store::validate_key(question_id)?;
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    super::super::store::schema(&tx)?;
    let view = super::super::conversation::question(&tx, question_id, Some("commander"))?;
    let q = &view.question;
    if q.respondent != "commander" || view.state != Asking::Yours {
        return Err("Secret is available only while this decision waits for the commander".into());
    }
    if let Target::Task { id } = super::super::threads::target(&tx, &q.thread)? {
        let task: journal::types::Task =
            journal::store::load(&tx, "SELECT document FROM tasks WHERE id=?1", &id)?;
        if task.state.phase == journal::generated::Phase::Cancelled {
            return Err("This decision's work was cancelled".into());
        }
    }
    let secret = q.secret.clone().ok_or("This question has no secret")?;
    let state: Option<(bool, i64)> = tx
        .query_row(
            "SELECT shown_at IS NOT NULL, recoveries FROM workspace_secret_reveals WHERE question=?1",
            [question_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let refuse = |message, reveal| -> Result<Value> { Err(Box::new(Refused { message, reveal })) };
    let recoveries = match (step, state) {
        (Step::Reveal, None) => {
            tx.execute(
                "INSERT INTO workspace_secret_reveals(question,actor,revealed_at) VALUES (?1,?2,strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
                params![question_id, actor],
            )?;
            0
        }
        (Step::Shown, Some((true, _))) => {
            return Ok(json!({"name": secret.name, "reveal": "shown"}));
        }
        (_, Some((true, _))) => return refuse("This secret was already shown once", "shown"),
        (Step::Reveal, Some(_)) => {
            return refuse(
                "This secret was issued but its display was not confirmed; recover it",
                "issued",
            );
        }
        (Step::Recover | Step::Shown, None) => {
            return refuse("This secret was not issued yet; reveal it once", "none");
        }
        (Step::Recover, Some((false, count))) => {
            tx.execute(
                "UPDATE workspace_secret_reveals SET recoveries=recoveries+1 WHERE question=?1",
                [question_id],
            )?;
            count + 1
        }
        (Step::Shown, Some((false, _))) => {
            tx.execute(
                "UPDATE workspace_secret_reveals SET shown_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE question=?1",
                [question_id],
            )?;
            tx.commit()?;
            return Ok(json!({"name": secret.name, "reveal": "shown"}));
        }
    };
    let value = super::secret_value(&secret.slug, &secret.destination, &secret.name)?;
    tx.commit()?;
    Ok(json!({"name": secret.name, "value": value, "reveal": "issued", "recoveries": recoveries}))
}
