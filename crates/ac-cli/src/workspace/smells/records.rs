use super::{Proposal, Result, proposal, redact, short};
use rusqlite::{Connection, params};

const CUES: [&str; 10] = [
    "약속",
    "하겠",
    "할게",
    "하겠습니다",
    "할 예정",
    "I will",
    "I'll",
    "I promise",
    "다음 작업에서",
    "나중에 하",
];

fn unrecorded_promises(db: &Connection, now: i64) -> Result<Vec<Proposal>> {
    let rows = db
        .prepare(
            "SELECT comments.id,comments.thread,comments.body FROM workspace_comments comments
             LEFT JOIN workspace_promises promises ON promises.id=comments.id OR promises.source=comments.id
             WHERE promises.id IS NULL AND unixepoch(comments.recorded_at)>=?1
             ORDER BY comments.sequence DESC LIMIT 80",
        )?
        .query_map([now - 2 * 86_400], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut output = Vec::new();
    for (id, thread, body) in rows {
        let Some(cue) = CUES.iter().find(|cue| body.contains(**cue)) else {
            continue;
        };
        let excerpt = redact(&body, 240);
        let recurrent = crate::storage::digest(excerpt.as_bytes());
        output.push(proposal(
            format!("record:promise:{id}"),
            "an agent statement may promise work that has no durable record",
            vec![
                format!("A recent comment in conversation {thread} contains the commitment cue {cue:?} and has no linked promise record."),
                format!("The locally redacted excerpt is: {excerpt}"),
                "An excerpt is not proof: reject rhetorical plans, reports of past work, and statements already owned by a task record.".into(),
            ],
            format!("구조 냄새 · 기록 없는 약속 후보 · {}", short(&recurrent, 12)),
            format!("약속처럼 읽히는 댓글 {id}에 연결된 약속 기록이 없습니다."),
            75,
        ));
        if output.len() == 4 {
            break;
        }
    }
    Ok(output)
}

fn automated_noise(db: &Connection, now: i64) -> Result<Vec<Proposal>> {
    let rows = db
        .prepare(
            "SELECT comments.thread,COUNT(*) FROM workspace_comments comments
             JOIN workspace_sessions sessions ON sessions.id=comments.actor
             WHERE json_extract(sessions.document,'$.engine') IN ('watch','systemd')
               AND unixepoch(comments.recorded_at)>=?1
             GROUP BY comments.thread HAVING COUNT(*)>=6 ORDER BY COUNT(*) DESC LIMIT 20",
        )?
        .query_map([now - 3600], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut output = Vec::new();
    for (thread, automated) in rows {
        let other: i64 = db.query_row(
            "SELECT COUNT(*) FROM workspace_comments comments
             LEFT JOIN workspace_sessions sessions ON sessions.id=comments.actor
             WHERE comments.thread=?1 AND unixepoch(comments.recorded_at)>=?2
               AND COALESCE(json_extract(sessions.document,'$.engine'),'') NOT IN ('watch','systemd')",
            params![thread, now - 86_400],
            |row| row.get(0),
        )?;
        if other == 0 {
            continue;
        }
        output.push(proposal(
            format!("record:noise:{}:{}", crate::storage::digest(thread.as_bytes()), now / 3600),
            "automated notices may be accumulating in a conversation about another matter",
            vec![
                format!("Conversation {thread} received {automated} comments from watch or systemd sessions in the last hour."),
                format!("The same conversation has {other} comments from other authors in the last day."),
                "No message bodies are supplied; judge only from the repeated automated volume and the concrete conversation identity.".into(),
            ],
            format!("구조 냄새 · 반복 자동 알림 · {}", short(&thread, 24)),
            format!("최근 한 시간 동안 한 대화에 자동 알림 {automated}개가 쌓였습니다."),
            70,
        ));
    }
    Ok(output)
}

pub(super) fn proposed(db: &Connection, now: i64) -> Result<Vec<Proposal>> {
    let mut output = unrecorded_promises(db, now)?;
    output.extend(automated_noise(db, now)?);
    output.truncate(8);
    Ok(output)
}
