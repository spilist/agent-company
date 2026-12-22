use super::{Message, NOW, Observation, Receiver, Refusal, Result, journal, overlord};
use rusqlite::{Connection, params};

pub fn started(db: &Connection) -> Result<&'static str> {
    static STARTED: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let now: String = db.query_row(NOW, [], |r| r.get(0))?;
    Ok(STARTED.get_or_init(|| now))
}

pub(super) fn note(
    db: &Connection,
    session: &str,
    receiver: Receiver,
    detail: String,
    (refused, refusal): (Vec<Message>, Option<Refusal>),
    target: Option<(&str, &str)>,
) -> Result<()> {
    let started = started(db)?;
    let previous: Vec<Observation> = journal::store::query(
        db,
        "SELECT document FROM workspace_receivers WHERE session=?1",
        [session],
    )?;
    if previous.first().is_some_and(|p| {
        p.observed_at.as_str() >= started
            && p.receiver == receiver
            && p.detail == detail
            && p.refused == refused
            && p.refusal == refusal
    }) {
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
        refusal,
        observed_at: db.query_row(NOW, [], |r| r.get(0))?,
    };
    db.execute("INSERT INTO workspace_receivers(session,document) VALUES (?1,?2) ON CONFLICT(session) DO UPDATE SET document=excluded.document",params![session,serde_json::to_string(&observation)?])?;
    let messages = &observation.refused;
    if !messages.is_empty() {
        let shape = match target {
            Some((base, pane)) if observation.refusal == Some(Refusal::InputBox) => {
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
