use super::{Message, NOW, Observation, Receiver, Result, journal, overlord};
use rusqlite::{Connection, params};

pub(super) fn note(
    db: &Connection,
    session: &str,
    receiver: Receiver,
    detail: String,
    refused: Vec<Message>,
    target: Option<(&str, &str)>,
) -> Result<()> {
    let previous: Vec<Observation> = journal::store::query(
        db,
        "SELECT document FROM workspace_receivers WHERE session=?1",
        [session],
    )?;
    if previous
        .first()
        .is_some_and(|p| p.receiver == receiver && p.detail == detail && p.refused == refused)
    {
        return Ok(());
    }
    let observation = Observation {
        session: session.into(),
        receiver,
        label: String::new(),
        detail,
        action: String::new(),
        blocked: false,
        refused,
        observed_at: db.query_row(NOW, [], |r| r.get(0))?,
    };
    db.execute("INSERT INTO workspace_receivers(session,document) VALUES (?1,?2) ON CONFLICT(session) DO UPDATE SET document=excluded.document",params![session,serde_json::to_string(&observation)?])?;
    let messages = &observation.refused;
    if !messages.is_empty() {
        let shape = match target {
            Some((base, pane))
                if observation
                    .detail
                    .starts_with("overlord: agent input is not clear") =>
            {
                overlord::prompt_shape(base, pane).unwrap_or_else(|| "unavailable".into())
            }
            _ => "not sampled".into(),
        };
        eprintln!(
            "ac delivery refused session={session:?} messages={} reason={:?} subsequent_prompt={shape}",
            serde_json::to_string(messages)?,
            observation.detail
        );
    } else {
        eprintln!(
            "ac delivery session={session:?} receiver={receiver:?} detail={:?}",
            observation.detail
        );
    }
    Ok(())
}
