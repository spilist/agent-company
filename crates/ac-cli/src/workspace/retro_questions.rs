use super::{Result, board::generated::unsettled, conversation, operations, types::Question};
use rusqlite::{Connection, params};

/// The latest unanswered, unsuperseded retro decision, if any.
pub fn open_retro_question(db: &Connection) -> Result<Option<String>> {
    let mut stmt = db.prepare("SELECT id FROM workspace_questions ORDER BY sequence")?;
    let ids: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .map(|r| r.map_err(|e| -> Box<dyn std::error::Error> { e.into() }))
        .collect::<Result<Vec<_>>>()?;
    let mut latest = None;
    for id in ids {
        let view = conversation::question(db, &id, None)?;
        if unsettled(view.state) && view.question.actor == "controller" {
            latest = Some(id);
        }
    }
    Ok(latest)
}

/// Retro insertion owned by retro::tick (actor `controller`, retro- keys, no manage guard).
/// Callers pass the open retro question from open_retro_question; supersedes may cross retro threads.
pub fn ask_retro(
    db: &Connection,
    key: &str,
    thread: &str,
    body: &str,
    supersedes: Option<&str>,
    at: &str,
) -> Result<()> {
    use operations::nonblank;
    nonblank(body, "Question")?;
    operations::validate_consumer(db, "commander")?;
    conversation::validate_links(db, &[])?;
    if let Some(id) = supersedes {
        let old = conversation::question(db, id, None)?;
        if !unsettled(old.state) {
            return Err("Replace only an unsuperseded question in this conversation".into());
        }
    }
    let basis = super::threads::basis(db, thread)?;
    let q = Question {
        id: key.into(),
        thread: thread.into(),
        actor: "controller".into(),
        basis: basis.clone(),
        response_basis: basis,
        body: body.into(),
        options: vec![],
        respondent: "commander".into(),
        affects: vec![],
        supersedes: supersedes.map(str::to_string),
        recorded_at: at.into(),
        about: None,
        grounds: String::new(),
        images: vec![],
        evidence_html: String::new(),
        mending: false,
        withdrawal: None,
    };
    let doc = serde_json::to_value(&q)?;
    db.execute(
        "INSERT OR IGNORE INTO workspace_questions(id,thread,supersedes,document) VALUES(?1,?2,?3,?4)",
        params![q.id, q.thread, q.supersedes, doc.to_string()],
    )?;
    Ok(())
}
