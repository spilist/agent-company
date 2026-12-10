use super::*;

fn initial_id(task: &str) -> String {
    storage::digest(
        serde_json::to_string(&(task, "late-initial-source"))
            .unwrap_or_default()
            .as_bytes(),
    )
}

/// A timed-out initial source may later arrive; make that uncertainty durable.
pub(crate) fn initial_expired(db: &Connection, task: &str) -> Result<()> {
    let id = initial_id(task);
    let exists: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_terminal_followups WHERE id=?1)",
        [&id],
        |r| r.get(0),
    )?;
    let count: i64 = db.query_row(
        "SELECT count(*) FROM workspace_terminal_followups",
        [],
        |r| r.get(0),
    )?;
    if !exists {
        compact::reclaim(db, count + 1 - CAPACITY)?;
    }
    let count: i64 = db.query_row(
        "SELECT count(*) FROM workspace_terminal_followups",
        [],
        |r| r.get(0),
    )?;
    if !exists && count >= CAPACITY {
        record_overflow(db)?;
        return Ok(());
    }
    db.execute("INSERT OR IGNORE INTO workspace_terminal_followups(id,task,invocation_token,source_actor,provider_session,prior_tool,later_tool,transcript,command_digest,state) SELECT ?2,task,invocation_token,actor,provider_session,tool_id,tool_id,transcript,command_digest,'pending' FROM workspace_tool_claims WHERE task=?1",params![task,id])?;
    unknown(
        db,
        &id,
        None,
        "The initial terminal context did not arrive before the worker's wait ended",
    )?;
    enroll_route(db, task)?;
    Ok(())
}

/// Re-fence a late receipt before it can be promoted.
pub(crate) fn initial_retry(db: &Connection, task: &str) -> Result<()> {
    db.execute("UPDATE workspace_terminal_followups SET state='pending',head_digest=NULL,source_digest=NULL,source=NULL,reason=NULL WHERE id=?1",[initial_id(task)])?;
    enroll_route(db, task)?;
    Ok(())
}

/// Publish the late initial input after its capture is committed, preserving uncertainty.
pub(crate) fn initial_promoted(root: &Path, task: &str) -> Result<()> {
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let id = initial_id(task);
    let receiver: Option<String> = db.query_row("SELECT r.session FROM workspace_terminal_followup_receivers r JOIN workspace_terminal_followups f ON f.id=r.followup WHERE r.followup=?1 AND f.state='pending' ORDER BY r.rowid DESC LIMIT 1",[&id],|r|r.get(0)).optional()?;
    if receiver.is_none() {
        drop(db);
        let mut db = storage::database(&root.join("journal.sqlite3"))?;
        let tx = journal::store::begin(&mut db)?;
        unknown(
            &tx,
            &id,
            None,
            "The initial context arrived without a receiver; read task sources after assignment",
        )?;
        tx.commit()?;
        return Ok(());
    }
    drop(db);
    let page = receiver
        .as_deref()
        .and_then(|actor| source_delivery::page(root, actor, task, 0).ok());
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    let tx = journal::store::begin(&mut db)?;
    let Some(page) = page else {
        unknown(
            &tx,
            &id,
            None,
            "The late initial context could not be retrieved",
        )?;
        tx.commit()?;
        return Ok(());
    };
    let head = page["head"].as_str();
    let event = page["messages"].as_array().and_then(|messages| {
        if messages.len() == 1 {
            messages.first()
        } else {
            None
        }
    });
    if let (Some(head), Some(event)) = (head, event) {
        let event: ac_agents::Event = serde_json::from_value(event.clone())?;
        if event
            .content
            .iter()
            .all(|part| part["type"] == "text" && part["text"].is_string())
        {
            let source = serde_json::to_string(&event)?;
            let digest = storage::digest(source.as_bytes());
            tx.execute("UPDATE workspace_terminal_followups SET state='ready',head_digest=?2,source_digest=?3,source=?4,reason='Initial context arrived after the worker wait; earlier input and relevance remain unknown' WHERE id=?1 AND state='pending'",params![id,head,digest,source])?;
            tx.commit()?;
            return Ok(());
        }
        unknown(
            &tx,
            &id,
            Some(head),
            "The late initial context contains attachments; read task sources and inspect them before acknowledging",
        )?;
        tx.commit()?;
        return Ok(());
    }
    unknown(
        &tx,
        &id,
        head,
        "The late initial context is unavailable or its origin is unknown",
    )?;
    tx.commit()?;
    Ok(())
}
