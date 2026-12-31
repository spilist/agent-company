use super::promise_outcomes::{OutcomeSource, link_outcome};
use super::{Result, amendments, lifecycle, promise_generated, relay, types::*};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;

const DEFAULT_WAKES: u64 = 40;
const DEFAULT_QUIET_MINUTES: u64 = 10;

fn setting_i64(db: &Connection, key: &str) -> Result<Option<i64>> {
    Ok(db
        .query_row(
            "SELECT value FROM workspace_settings WHERE key=?1",
            [key],
            |row| row.get(0),
        )
        .optional()?)
}

fn origin(
    db: &Connection,
    thread: &str,
    comment: &str,
    body: &str,
) -> Result<Option<&'static str>> {
    let actor: String = db.query_row(
        "SELECT actor FROM workspace_comments WHERE id=?1 AND thread=?2",
        params![comment, thread],
        |row| row.get(0),
    )?;
    if actor == "commander" {
        return Ok(Some("commander"));
    }
    if body.starts_with(relay::LABEL) {
        return Ok(Some("unverified_quote"));
    }
    if relay::goal_proposal(thread, comment, body).is_some() {
        return Ok(Some("goal_proposal"));
    }
    if actor == "controller" {
        return Ok(Some("routine"));
    }
    Ok(None)
}

pub fn digest_matches(db: &Connection, thread: &str, comment: &str, digest: &str) -> Result<bool> {
    Ok(current_digest(db, thread, comment)? == digest)
}

fn current_digest(db: &Connection, thread: &str, comment: &str) -> Result<String> {
    let original: String = db.query_row(
        "SELECT digest FROM workspace_comments WHERE id=?1 AND thread=?2",
        params![comment, thread],
        |row| row.get(0),
    )?;
    let latest = amendments::latest(db, comment)?;
    Ok(latest.map_or(original, |a| a.digest))
}

fn wakes_used(db: &Connection, actor: &str, baseline: i64) -> Result<u64> {
    let count: i64 = db.query_row(
        "SELECT COUNT(*) FROM workspace_requests
         WHERE json_extract(request,'$.actor')=?1 AND sequence>?2
           AND json_extract(request,'$.command.operation')='wake'",
        params![actor, baseline],
        |row| row.get(0),
    )?;
    Ok(u64::try_from(count.max(0))?)
}

fn last_wake_at(db: &Connection, actor: &str, baseline: i64) -> Result<Option<String>> {
    Ok(db
        .query_row(
            "SELECT json_extract(receipt,'$.recorded_at') FROM workspace_requests
             WHERE json_extract(request,'$.actor')=?1 AND sequence>?2
               AND json_extract(request,'$.command.operation')='wake'
             ORDER BY sequence DESC LIMIT 1",
            params![actor, baseline],
            |row| row.get(0),
        )
        .optional()?
        .flatten())
}

fn require_unhandled(
    db: &Connection,
    thread: &str,
    comment: &str,
    digest: &str,
    delivering_open_work: bool,
) -> Result<()> {
    if !super::owed::routed_to_main(db, thread)? {
        return Err("A stand-in wake names an input on a main-routed conversation".into());
    }
    super::main_history::ensure_binds(db)?;
    let spent: bool = db.query_row(
        "SELECT EXISTS(
           SELECT 1 FROM workspace_message_outcomes o
           JOIN workspace_requests r ON r.key=o.id
           JOIN workspace_comments source ON source.id=o.source AND source.thread=o.thread
           LEFT JOIN workspace_requests reply ON reply.key=o.reference
           LEFT JOIN workspace_stand_in_wakes w ON o.kind='work'
             AND w.thread=o.thread AND w.comment=o.source AND w.effect=o.reference
           WHERE o.thread=?1 AND o.source=?2
             AND (o.kind IN ('answered','declined','resolved','handed_over') OR (o.kind='work' AND NOT ?4))
             AND (json_extract(r.request,'$.actor')='commander'
                  OR EXISTS(SELECT 1 FROM main_binds b
                     WHERE b.session=json_extract(r.request,'$.actor')
                       AND b.sequence<r.sequence AND r.sequence<b.until)
                  OR (o.kind='work' AND w.actor=json_extract(r.request,'$.actor'))
                  OR EXISTS(SELECT 1 FROM direct_replies d WHERE d.id=o.id AND d.handover))
             AND CASE o.kind
               WHEN 'work' THEN COALESCE(w.digest=?3,
                 r.sequence>=COALESCE((SELECT MAX(ar.sequence) FROM workspace_amendments am
                     JOIN workspace_requests ar ON ar.key=am.id WHERE am.comment=o.source),0))
               WHEN 'resolved' THEN json_extract(r.request,'$.command.digest')=?3
               ELSE COALESCE(json_extract(reply.request,'$.command.reply_digest'),source.digest)=?3
             END)",
        params![thread, comment, digest, delivering_open_work],
        |row| row.get(0),
    )?;
    if spent {
        return Err("That input is already handled by main or a stand-in".into());
    }
    Ok(())
}

pub fn execute(db: &Connection, request: &Request, at: &str) -> Result<serde_json::Value> {
    let Command::Wake {
        thread,
        comment,
        digest,
    } = &request.command
    else {
        return Err("A wake operation is required".into());
    };
    nonblank(digest, "Wake digest")?;
    let grant = lifecycle::stand_in_grant_for(db, &request.actor)?
        .ok_or("Only the active unlocked stand-in while main is vacant may wake")?;

    let current = current_digest(db, thread, comment)?;
    if current != *digest {
        return Err("The named input changed; read its latest version before waking".into());
    }
    let body: String = db.query_row(
        "SELECT COALESCE((SELECT body FROM workspace_amendments WHERE comment=c.id ORDER BY sequence DESC LIMIT 1),c.body)
         FROM workspace_comments c WHERE c.id=?1 AND c.thread=?2",
        params![comment, thread],
        |row| row.get(0),
    )?;
    let origin = origin(db, thread, comment, &body)?
        .ok_or("A stand-in wake names a commander, relayed, proposed or routine input")?;

    require_unhandled(db, thread, comment, digest, false)?;

    let baseline = setting_i64(db, &format!("stand_in_unlocked_at:{grant}"))?.unwrap_or(0);
    let max_wakes = setting_i64(db, "stand_in_wakes")?
        .unwrap_or(DEFAULT_WAKES as i64)
        .max(0) as u64;
    let used = wakes_used(db, &request.actor, baseline)?;
    if used >= max_wakes {
        return Err(format!(
            "The stand-in wake budget is spent ({used} of {max_wakes}); the commander must unlock again or raise it"
        )
        .into());
    }
    let quiet = setting_i64(db, "stand_in_quiet_minutes")?
        .unwrap_or(DEFAULT_QUIET_MINUTES as i64)
        .max(0) as u64;
    if quiet > 0
        && let Some(previous) = last_wake_at(db, &request.actor, baseline)?
        && let (Some(earlier), Some(now)) = (
            super::task_time::seconds(&previous),
            super::task_time::seconds(at),
        )
        && now.saturating_sub(earlier) < i64::try_from(quiet * 60)?
    {
        return Err("The stand-in quiet period has not elapsed since its last wake".into());
    }

    let occurred: Option<(String, String, i64, String)> = db
        .query_row(
            "SELECT actor,grant_id,unlock_after,state FROM workspace_stand_in_wakes
             WHERE thread=?1 AND comment=?2 AND digest=?3",
            params![thread, comment, digest],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?;
    if let Some((claimed_actor, claimed_grant, claimed_after, state)) = occurred {
        if state != "claimed" {
            return Err("That input was already opened or handed over".into());
        }
        if claimed_actor == request.actor && claimed_grant == grant && claimed_after == baseline {
            return Err("That input was already claimed by another wake request".into());
        }
        db.execute(
            "DELETE FROM workspace_stand_in_wakes WHERE thread=?1 AND comment=?2 AND digest=?3",
            params![thread, comment, digest],
        )?;
    }
    let inserted = db.execute(
        "INSERT INTO workspace_stand_in_wakes(thread,comment,digest,origin,actor,grant_id,unlock_after,request_key,state,effect,created_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,'claimed',NULL,?9)",
        params![thread, comment, digest, origin, request.actor, grant, baseline, request.key, at],
    );
    if let Err(error) = inserted {
        if error.to_string().contains("UNIQUE") {
            return Err("That input was already claimed by another wake request".into());
        }
        return Err(error.into());
    }
    Ok(json!({
        "thread": thread,
        "comment": comment,
        "digest": digest,
        "origin": origin,
        "grant": grant,
        "state": "claimed",
        "wakes_used": used + 1,
        "wakes_remaining": max_wakes.saturating_sub(used + 1),
    }))
}

fn consume(
    db: &Connection,
    actor: &str,
    thread: &str,
    comment: &str,
    wake_key: Option<&str>,
    state: &str,
    effect: &str,
) -> Result<()> {
    if !matches!(state, "opened" | "handed_over") {
        return Err("Unknown stand-in claim transition".into());
    }
    let latest = current_digest(db, thread, comment)?;
    let wake_key = wake_key.ok_or("A stand-in action needs its wake request key")?;
    let grant = lifecycle::stand_in_grant_for(db, actor)?
        .ok_or("Only the active unlocked stand-in may act on a wake claim")?;
    let baseline = setting_i64(db, &format!("stand_in_unlocked_at:{grant}"))?.unwrap_or(0);
    let prior: Option<String> = db
        .query_row(
            "SELECT state FROM workspace_stand_in_wakes
         WHERE thread=?1 AND comment=?2 AND digest=?3 AND request_key=?4",
            params![thread, comment, latest, wake_key],
            |row| row.get(0),
        )
        .optional()?;
    let delivering_open_work = match prior.as_deref() {
        Some("claimed") => false,
        Some("opened") if state == "handed_over" => true,
        Some(_) => return Err("That input was already opened or handed over".into()),
        None => return Err("That action needs the current wake for this input".into()),
    };
    require_unhandled(db, thread, comment, &latest, delivering_open_work)?;
    let changed = db.execute(
        "UPDATE workspace_stand_in_wakes
         SET state=?1, effect=CASE WHEN state='opened' THEN effect ELSE ?2 END
         WHERE thread=?3 AND comment=?4 AND digest=?5 AND request_key=?6 AND state=?7
           AND (state='opened' OR (actor=?8 AND grant_id=?9 AND unlock_after=?10))",
        params![
            state, effect, thread, comment, latest, wake_key, prior, actor, grant, baseline
        ],
    )?;
    if changed != 1 {
        return Err("The stand-in claim changed concurrently; read it again".into());
    }
    Ok(())
}

pub fn reply_outcome<'a>(db: &Connection, request: &'a Request) -> Result<&'a str> {
    let Command::Comment {
        thread,
        outcome,
        in_reply_to,
        reply_digest,
        wake_key,
        ..
    } = &request.command
    else {
        return Err("A comment is required".into());
    };
    if outcome.is_some() && in_reply_to.is_none() {
        return Err("A response outcome needs its commander message".into());
    }
    let chosen = outcome.as_deref().unwrap_or("answered");
    if !promise_generated::reply_kind(chosen) {
        return Err("A reply outcome must be answered, declined or handed_over".into());
    }
    if chosen == "handed_over" {
        if reply_digest.is_none() || wake_key.is_none() {
            return Err("A handed_over reply needs a wake and the current reply_digest".into());
        }
        return Ok("handed_over");
    }
    if wake_key.is_some() {
        return Err("Only a handover reply can name a wake".into());
    }
    if in_reply_to.is_some() || reply_digest.is_some() {
        check_message_outcome(db, request, thread, chosen)?;
    }
    Ok(chosen)
}

pub fn hand_over_reply(db: &Connection, request: &Request) -> Result<String> {
    let Command::Comment {
        thread,
        in_reply_to: Some(source),
        reply_digest: Some(digest),
        wake_key,
        ..
    } = &request.command
    else {
        return Err("A handover needs a source comment and digest".into());
    };
    if !digest_matches(db, thread, source, digest)? {
        return Err("The source input changed; read its latest version before replying".into());
    }
    let origin: String = db.query_row(
        "SELECT origin FROM workspace_stand_in_wakes WHERE thread=?1 AND comment=?2 AND digest=?3",
        params![thread, source, digest],
        |row| row.get(0),
    )?;
    consume(
        db,
        &request.actor,
        thread,
        source,
        wake_key.as_deref(),
        "handed_over",
        &request.key,
    )?;
    link_outcome(
        db,
        &request.key,
        thread,
        OutcomeSource::Wake(source),
        "handed_over",
        &request.key,
        None,
    )?;
    Ok(origin)
}

pub fn link_work(db: &Connection, request: &Request, task: &str) -> Result<()> {
    let Command::Work {
        thread,
        in_reply_to,
        wake_key,
        ..
    } = &request.command
    else {
        return Err("A work command is required".into());
    };
    let Some(source) = in_reply_to else {
        return if wake_key.is_none() {
            Ok(())
        } else {
            Err("A wake key needs a source comment".into())
        };
    };
    if lifecycle::stand_in_grant_for(db, &request.actor)?.is_some() {
        consume(
            db,
            &request.actor,
            thread,
            source,
            wake_key.as_deref(),
            "opened",
            task,
        )?;
        return link_outcome(
            db,
            &request.key,
            thread,
            OutcomeSource::Wake(source),
            "work",
            task,
            None,
        );
    }
    check_message_outcome(db, request, thread, "work")?;
    if wake_key.is_some() {
        return Err("Only the active stand-in can open work with a wake".into());
    }
    link_outcome(
        db,
        &request.key,
        thread,
        OutcomeSource::Commander(source),
        "work",
        task,
        None,
    )
}

pub fn check_message_outcome(
    db: &Connection,
    request: &Request,
    thread: &str,
    kind: &str,
) -> Result<()> {
    if kind == "handed_over" {
        return Err(
            "handed_over is recorded only through a comment reply with a wake claim".into(),
        );
    }
    if request.actor == "commander" {
        return Ok(());
    }
    let Some(officer) = lifecycle::stand_in_session(db)? else {
        return Ok(());
    };
    if officer.session == request.actor {
        return Err("A stand-in reply must record outcome handed_over".into());
    }
    if super::owed::routed_to_main(db, thread)? {
        return Err("Only the stand-in or the commander may respond for a vacant main".into());
    }
    Ok(())
}
