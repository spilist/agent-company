use super::{Delivery, generated, held, main_history};
use crate::{
    journal,
    workspace::{Result, amendments},
};
use rusqlite::{Connection, params};

pub(super) const NOT_DELIVERED: &str = "Not delivered:";

pub(super) fn undo_failed_problem(error: impl std::fmt::Display) -> String {
    format!("{NOT_DELIVERED} the refusal could not be taken back ({error})")
}

pub(super) fn undo(db: &mut Connection, session: &str, id: &str) -> Result<Delivery> {
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let refused: Delivery = journal::store::load(
        &tx,
        "SELECT document FROM workspace_deliveries WHERE id=?1",
        id,
    )?;
    main_history::ensure(&tx)?;
    let mut reads = tx.prepare("SELECT digest FROM main_events WHERE operation='acknowledge' AND session=?1 AND comment=?2 AND digest IS NOT NULL")?;
    for message in &refused.messages {
        let gave = amendments::version(&tx, &message.id, &message.digest)?;
        let now = held(&tx, session, &message.id)?;
        let mut read = None;
        for digest in reads.query_map(params![session, message.id], |r| r.get::<_, String>(0))? {
            let text = amendments::version(&tx, &message.id, &digest?)?;
            read = Some(generated::acknowledged(read, text));
        }
        match generated::restored(now, gave, read, message.corrects) {
            Some(holds) => tx.execute(
                "UPDATE workspace_acknowledgements SET amendment=?3 WHERE session=?1 AND comment=?2",
                params![session, message.id, i64::try_from(holds)?],
            )?,
            None => tx.execute(
                "DELETE FROM workspace_acknowledgements WHERE session=?1 AND comment=?2",
                params![session, message.id],
            )?,
        };
    }
    drop(reads);
    tx.execute("DELETE FROM workspace_deliveries WHERE id=?1", [id])?;
    tx.commit()?;
    Ok(refused)
}
