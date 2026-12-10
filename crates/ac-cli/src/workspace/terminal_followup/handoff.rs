use super::*;

type HandoffRow = (
    String,
    String,
    String,
    Option<String>,
    String,
    Option<String>,
    Option<String>,
);

/// Offer a bounded observation. A hook response does not acknowledge receipt.
pub(crate) fn hand(
    db: &mut Connection,
    root: &Path,
    actor: &str,
    provider: &str,
    limit: u64,
) -> Result<Option<String>> {
    let tx = journal::store::begin(db)?;
    let session = super::super::store::load_session(&tx, actor)?;
    if session.provider_session != provider {
        return Err("The hook session does not match this credential".into());
    }
    let row: Option<HandoffRow> = tx.query_row("SELECT f.id,f.task,f.state,f.source,f.source_digest,f.head_digest,f.reason FROM workspace_terminal_followups f JOIN workspace_terminal_followup_receivers r ON r.followup=f.id WHERE r.session=?1 AND f.state IN ('ready','unknown') AND (r.acknowledged_digest IS NULL OR r.acknowledged_digest!=f.source_digest) ORDER BY f.rowid LIMIT 1",[actor],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?))).optional()?;
    let Some((id, task, state, source, digest, head, reason)) = row else {
        let Some(notice) = notice::first(&tx, actor)? else {
            return Ok(None);
        };
        return Ok(Some(format!(
            "{}\nRead: ac workspace task-followup ENDPOINT CREDENTIAL {} {}\nAfter understanding the unknown, acknowledge: ac workspace task-followup ENDPOINT CREDENTIAL {} {} - {}\n",
            notice.reason, notice.task, notice.id, notice.task, notice.id, notice.digest
        )));
    };
    let text = if state == "ready" {
        if !verify_source(&tx, root, &id)? {
            return Err("Follow-up source could not be reverified".into());
        }
        let source = source.ok_or("A ready follow-up has no source")?;
        if storage::digest(source.as_bytes()) != digest {
            return Err("Follow-up source is damaged".into());
        }
        let event: ac_agents::Event = serde_json::from_str(&source)?;
        if event
            .content
            .iter()
            .any(|part| part["type"] != "text" || !part["text"].is_string())
        {
            return Err("Follow-up attachment coverage is unknown".into());
        }
        let body = event
            .content
            .iter()
            .filter_map(|part| part["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        format!(
            "Later terminal context for {task}; relevance is unverified and earlier context may be unknown. Source event: {}\n{body}\n",
            event.id
        )
    } else {
        if !verify_unknown(&tx, &id)? {
            return Err("Unknown follow-up status is damaged".into());
        }
        format!(
            "Terminal context for {task}: {}.\n",
            reason
                .as_deref()
                .unwrap_or("Contents and relevance are unknown")
        )
    };
    let head = head.as_deref().unwrap_or("-");
    let instructions = format!(
        "Read: ac workspace task-followup ENDPOINT CREDENTIAL {task} {id}\nIf the source has attachments, read and inspect them with: ac workspace task-sources ENDPOINT CREDENTIAL {task}\nAfter reading or acknowledging the stated unknown: ac workspace task-followup ENDPOINT CREDENTIAL {task} {id} {head} {digest}\n"
    );
    if text.len() + instructions.len() > usize::try_from(limit)? {
        return Ok(Some(format!(
            "Terminal context for {task} exceeds this hook's limit.\n{instructions}"
        )));
    }
    Ok(Some(format!("{text}{instructions}")))
}

pub(crate) fn recipients(db: &Connection) -> Result<Vec<String>> {
    let mut recipients: Vec<String> = db.prepare("SELECT DISTINCT r.session FROM workspace_terminal_followups f JOIN workspace_terminal_followup_receivers r ON r.followup=f.id WHERE f.state IN ('ready','unknown') AND (r.acknowledged_digest IS NULL OR r.acknowledged_digest!=f.source_digest)")?
        .query_map([],|r|r.get(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    recipients.extend(notice::recipients(db)?);
    recipients.sort();
    recipients.dedup();
    Ok(recipients)
}
