use crate::Result;
use rusqlite::Connection;

const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS capture(session TEXT PRIMARY KEY, path TEXT NOT NULL UNIQUE, stamp TEXT NOT NULL, tool TEXT NOT NULL, size INTEGER NOT NULL, offset INTEGER NOT NULL, hash BLOB NOT NULL, carry BLOB NOT NULL, complete INTEGER NOT NULL, digest TEXT); CREATE TABLE IF NOT EXISTS chunks(session TEXT NOT NULL, offset INTEGER NOT NULL, bytes BLOB NOT NULL, PRIMARY KEY(session,offset)); CREATE TABLE IF NOT EXISTS rows(session TEXT NOT NULL, id TEXT NOT NULL, body BLOB NOT NULL, finish INTEGER NOT NULL, PRIMARY KEY(session,id)); CREATE TABLE IF NOT EXISTS tools(session TEXT NOT NULL, id TEXT NOT NULL, row_id TEXT NOT NULL, hits INTEGER NOT NULL, PRIMARY KEY(session,id,row_id)); CREATE TABLE IF NOT EXISTS heads(session TEXT NOT NULL, digest TEXT NOT NULL, size INTEGER NOT NULL, PRIMARY KEY(session,digest));";

/// Upgrade the original single-session capture atomically; never discard an existing head.
pub(super) fn setup(db: &mut Connection) -> Result<()> {
    let tx = db.transaction()?;
    let old: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('capture') WHERE name='id')",
        [],
        |r| r.get(0),
    )?;
    if old {
        let captures: i64 = tx.query_row("SELECT count(*) FROM capture", [], |r| r.get(0))?;
        if captures == 0 {
            let leftovers: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM chunks) OR EXISTS(SELECT 1 FROM rows) OR EXISTS(SELECT 1 FROM tools) OR EXISTS(SELECT 1 FROM heads)", [], |r| r.get(0))?;
            if leftovers {
                return Err("Source archive contains unowned data".into());
            }
        }
        tx.execute_batch("ALTER TABLE capture RENAME TO capture_v1; ALTER TABLE chunks RENAME TO chunks_v1; ALTER TABLE rows RENAME TO rows_v1; ALTER TABLE tools RENAME TO tools_v1; ALTER TABLE heads RENAME TO heads_v1;")?;
        tx.execute_batch(SCHEMA)?;
        tx.execute_batch("INSERT INTO capture SELECT session,path,stamp,tool,size,offset,hash,carry,complete,digest FROM capture_v1; INSERT INTO chunks SELECT c.session,x.offset,x.bytes FROM chunks_v1 x CROSS JOIN capture_v1 c; INSERT INTO rows SELECT c.session,x.id,x.body,x.finish FROM rows_v1 x CROSS JOIN capture_v1 c; INSERT INTO tools SELECT c.session,x.id,x.row_id,x.hits FROM tools_v1 x CROSS JOIN capture_v1 c; INSERT INTO heads SELECT c.session,x.digest,x.size FROM heads_v1 x CROSS JOIN capture_v1 c; DROP TABLE tools_v1; DROP TABLE rows_v1; DROP TABLE chunks_v1; DROP TABLE heads_v1; DROP TABLE capture_v1;")?;
    } else {
        tx.execute_batch(SCHEMA)?;
    }
    tx.commit()?;
    Ok(())
}
