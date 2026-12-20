use super::super::verify_receipt::{Admission, Receipt};
use rusqlite::{Connection, OptionalExtension, params};

const TABLE: &str = "workspace_verification_receipts";
const MISSING: &str = "no verification receipt recorded for this report";

fn table_exists(db: &Connection) -> Result<bool, String> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='workspace_verification_receipts')",
        [],
        |row| row.get(0),
    )
    .map_err(|error| error.to_string())
}

fn has_commit_column(db: &Connection) -> Result<bool, String> {
    if !table_exists(db)? {
        return Ok(false);
    }
    db.column_exists(None, TABLE, "commit_oid")
        .map_err(|error| error.to_string())
}

pub(super) fn record(
    db: &Connection,
    report: &str,
    commit: Option<&str>,
    admission: &Admission,
    recorded_at: &str,
) -> Result<(), String> {
    let millis = admission
        .receipt
        .as_ref()
        .map(|receipt| i64::try_from(receipt.millis).unwrap_or(i64::MAX));
    db.execute(
        "INSERT OR REPLACE INTO workspace_verification_receipts(report,commit_oid,tree,fingerprint,millis,reason,recorded_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![
            report,
            commit,
            admission.tree.as_deref(),
            admission.receipt.as_ref().map(|receipt| receipt.fingerprint.as_str()),
            millis,
            admission.reason.as_deref(),
            recorded_at,
        ],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

pub(super) fn verified(db: &Connection, report: &str, commit: &str) -> Result<bool, String> {
    if !has_commit_column(db)? {
        return Ok(false);
    }
    let row = db
        .query_row(
            "SELECT commit_oid,tree,fingerprint,millis,reason FROM workspace_verification_receipts WHERE report=?1",
            [report],
            |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<i64>>(3)?,
                    row.get::<_, Option<String>>(4)?,
                ))
            },
        )
        .optional()
        .map_err(|error| error.to_string())?;
    Ok(match row {
        Some((Some(stored), Some(tree), Some(fingerprint), Some(millis), None))
            if stored == commit =>
        {
            u64::try_from(millis).is_ok_and(|millis| {
                Receipt {
                    tree,
                    fingerprint,
                    millis,
                }
                .validate()
                .is_ok()
            })
        }
        _ => false,
    })
}

pub(super) fn reason(
    db: &Connection,
    report: &str,
    commit: &str,
) -> Result<Option<String>, String> {
    if !has_commit_column(db)? {
        return Ok(Some(MISSING.into()));
    }
    let row = db
        .query_row(
            "SELECT commit_oid,reason FROM workspace_verification_receipts WHERE report=?1",
            [report],
            |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, Option<String>>(1)?,
                ))
            },
        )
        .optional()
        .map_err(|error| error.to_string())?;
    Ok(match row {
        Some((Some(stored), _)) if stored != commit => Some(MISSING.into()),
        Some((Some(_), Some(reason))) => Some(reason),
        Some((Some(_), None)) => Some("verification receipt is invalid".into()),
        _ => Some(MISSING.into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::verify_receipt::Receipt;

    fn db() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE workspace_verification_receipts (report TEXT PRIMARY KEY, commit_oid TEXT, tree TEXT, fingerprint TEXT, millis INTEGER, reason TEXT, recorded_at TEXT NOT NULL);",
        )
        .unwrap();
        db
    }

    #[test]
    fn only_a_valid_exact_commit_receipt_admits_and_a_refusal_keeps_its_reason() {
        let db = db();
        let tree = "a".repeat(40);
        let commit = "c".repeat(40);
        let other = "d".repeat(40);
        let receipt = Receipt {
            tree: tree.clone(),
            fingerprint: "b".repeat(64),
            millis: 123,
        };
        let valid = Admission {
            tree: Some(tree.clone()),
            receipt: Some(receipt.clone()),
            reason: None,
        };
        record(&db, "valid", Some(&commit), &valid, "now").unwrap();
        assert!(verified(&db, "valid", &commit).unwrap());
        assert!(!verified(&db, "valid", &other).unwrap());
        assert_eq!(
            reason(&db, "valid", &other).unwrap().as_deref(),
            Some(MISSING)
        );
        let refused = Admission {
            tree: Some(tree.clone()),
            receipt: None,
            reason: Some("no verification marker for tree aaaaaaaaaaaa".into()),
        };
        record(&db, "refused", Some(&commit), &refused, "now").unwrap();
        assert!(!verified(&db, "refused", &commit).unwrap());
        assert_eq!(
            reason(&db, "refused", &commit).unwrap().as_deref(),
            Some("no verification marker for tree aaaaaaaaaaaa")
        );
        let invalid = Admission {
            tree: Some(tree),
            receipt: Some(Receipt {
                tree: "e".repeat(40),
                fingerprint: "not-a-sha".into(),
                millis: 123,
            }),
            reason: None,
        };
        record(&db, "invalid", Some(&commit), &invalid, "now").unwrap();
        assert!(!verified(&db, "invalid", &commit).unwrap());
        assert_eq!(
            reason(&db, "invalid", &commit).unwrap().as_deref(),
            Some("verification receipt is invalid")
        );
        assert_eq!(
            reason(&db, "absent", &commit).unwrap().as_deref(),
            Some(MISSING)
        );
    }

    #[test]
    fn an_old_receipt_table_without_commit_reads_as_unverified_instead_of_failing() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE workspace_verification_receipts (report TEXT PRIMARY KEY, tree TEXT, fingerprint TEXT, millis INTEGER, reason TEXT, recorded_at TEXT NOT NULL);",
        )
        .unwrap();
        assert!(!verified(&db, "r", &"c".repeat(40)).unwrap());
        assert_eq!(
            reason(&db, "r", &"c".repeat(40)).unwrap().as_deref(),
            Some(MISSING)
        );
    }
}
