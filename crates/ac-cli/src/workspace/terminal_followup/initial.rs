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
    let receiver: Option<String> = db.query_row("SELECT r.session FROM workspace_terminal_followup_receivers r JOIN workspace_terminal_followups f ON f.id=r.followup JOIN workspace_threads w ON json_extract(w.target,'$.kind')='task' AND json_extract(w.target,'$.id')=f.task AND w.session=r.session WHERE r.followup=?1 AND f.state='pending' LIMIT 1",[&id],|r|r.get(0)).optional()?;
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
    let selected = receiver
        .as_deref()
        .and_then(|actor| nearest_event(root, actor, task).ok());
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    let tx = journal::store::begin(&mut db)?;
    let Some((head, event)) = selected else {
        unknown(
            &tx,
            &id,
            None,
            "The late initial context could not be retrieved",
        )?;
        tx.commit()?;
        return Ok(());
    };
    let current: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM workspace_tool_claims WHERE task=?1 AND state IN ('ready','partial') AND head_digest=?2)",params![task,head],|r|r.get(0))?;
    if !current {
        tx.commit()?;
        return Ok(());
    }
    if let Some(event) = event {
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
            Some(&head),
            "The late initial context contains attachments; read task sources and inspect them before acknowledging",
        )?;
        tx.commit()?;
        return Ok(());
    }
    unknown(
        &tx,
        &id,
        Some(&head),
        "The late initial context is unavailable or its origin is unknown",
    )?;
    tx.commit()?;
    Ok(())
}

/// Select only the nearest verified input, even when a full-access page includes
/// older people. Every page must describe the same pinned head and attribution.
fn nearest_event(
    root: &Path,
    actor: &str,
    task: &str,
) -> Result<(String, Option<ac_agents::Event>)> {
    select_pages(|offset| source_delivery::page(root, actor, task, offset))
}

fn select_pages(
    mut page: impl FnMut(usize) -> Result<Value>,
) -> Result<(String, Option<ac_agents::Event>)> {
    let mut offset = 0usize;
    let mut total_bytes = 0usize;
    let mut basis: Option<(String, String, Value)> = None;
    loop {
        let current = page(offset)?;
        if !matches!(current["state"].as_str(), Some("ready" | "partial")) {
            return Err("Initial source is not ready".into());
        }
        let head = current["head"]
            .as_str()
            .ok_or("Initial source head is absent")?
            .to_owned();
        let coverage = current["coverage"]
            .as_str()
            .ok_or("Initial source coverage is absent")?
            .to_owned();
        let nearest = current
            .get("nearest_verified_input")
            .ok_or("Initial nearest input is absent")?
            .clone();
        if basis
            .as_ref()
            .is_some_and(|expected| expected != &(head.clone(), coverage.clone(), nearest.clone()))
        {
            return Err("Initial source changed while reading pages".into());
        }
        basis = Some((head.clone(), coverage, nearest.clone()));
        total_bytes = total_bytes
            .checked_add(serde_json::to_vec(&current)?.len())
            .ok_or("Initial source size overflow")?;
        if total_bytes > 16 * 1024 * 1024 {
            return Err("Initial source exceeds the retrieval bound".into());
        }
        if nearest.is_null() {
            return Ok((head, None));
        }
        let event_id = nearest["event"]
            .as_str()
            .ok_or("Initial nearest input identity is malformed")?;
        let messages = current["messages"]
            .as_array()
            .ok_or("Initial source page is malformed")?;
        if let Some(event) = messages
            .iter()
            .find(|event| event["id"].as_str() == Some(event_id))
        {
            return Ok((head, Some(serde_json::from_value(event.clone())?)));
        }
        let Some(next) = current["next_offset"].as_u64() else {
            return Err("Initial nearest input was not returned".into());
        };
        let next = usize::try_from(next)?;
        if next <= offset {
            return Err("Initial source cursor did not advance".into());
        }
        offset = next;
    }
}
