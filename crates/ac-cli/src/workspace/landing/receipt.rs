use super::super::verify_receipt::{Admission, Receipt};
use rusqlite::{Connection, OptionalExtension, params};

fn table_exists(db: &Connection) -> Result<bool, String> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='workspace_verification_receipts')",
        [],
        |row| row.get(0),
    )
    .map_err(|error| error.to_string())
}

pub(super) fn recorded(db: &Connection, report: &str) -> Result<bool, String> {
    if !table_exists(db)? {
        return Ok(false);
    }
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_verification_receipts WHERE report=?1)",
        [report],
        |row| row.get(0),
    )
    .map_err(|error| error.to_string())
}

pub(super) fn record(
    db: &Connection,
    report: &str,
    admission: &Admission,
    recorded_at: &str,
) -> Result<(), String> {
    let millis = admission
        .receipt
        .as_ref()
        .map(|receipt| i64::try_from(receipt.millis).unwrap_or(i64::MAX));
    db.execute(
        "INSERT OR REPLACE INTO workspace_verification_receipts(report,tree,fingerprint,millis,reason,recorded_at) VALUES (?1,?2,?3,?4,?5,?6)",
        params![
            report,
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

pub(super) fn verified(db: &Connection, report: &str) -> Result<bool, String> {
    if !table_exists(db)? {
        return Ok(false);
    }
    let row = db
        .query_row(
            "SELECT tree,fingerprint,millis,reason FROM workspace_verification_receipts WHERE report=?1",
            [report],
            |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<i64>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                ))
            },
        )
        .optional()
        .map_err(|error| error.to_string())?;
    Ok(match row {
        Some((Some(tree), Some(fingerprint), Some(millis), None)) => u64::try_from(millis)
            .is_ok_and(|millis| {
                Receipt {
                    tree,
                    fingerprint,
                    millis,
                }
                .validate()
                .is_ok()
            }),
        _ => false,
    })
}

pub(super) fn reason(db: &Connection, report: &str) -> Result<Option<String>, String> {
    if !table_exists(db)? {
        return Ok(Some(
            "no verification receipt recorded for this report".into(),
        ));
    }
    let row = db
        .query_row(
            "SELECT reason FROM workspace_verification_receipts WHERE report=?1",
            [report],
            |row| row.get::<_, Option<String>>(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    Ok(match row {
        Some(Some(reason)) => Some(reason),
        Some(None) => Some("verification receipt is invalid".into()),
        None => Some("no verification receipt recorded for this report".into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::verify_receipt::Receipt;

    fn db() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE workspace_verification_receipts (report TEXT PRIMARY KEY, tree TEXT, fingerprint TEXT, millis INTEGER, reason TEXT, recorded_at TEXT NOT NULL);",
        )
        .unwrap();
        db
    }

    #[test]
    fn only_a_valid_receipt_admits_and_a_refusal_keeps_its_reason() {
        let db = db();
        let tree = "a".repeat(40);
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
        record(&db, "valid", &valid, "now").unwrap();
        assert!(verified(&db, "valid").unwrap());
        let refused = Admission {
            tree: Some(tree.clone()),
            receipt: None,
            reason: Some("no verification marker for tree aaaaaaaaaaaa".into()),
        };
        record(&db, "refused", &refused, "now").unwrap();
        assert!(!verified(&db, "refused").unwrap());
        assert_eq!(
            reason(&db, "refused").unwrap().as_deref(),
            Some("no verification marker for tree aaaaaaaaaaaa")
        );
        let invalid = Admission {
            tree: Some(tree),
            receipt: Some(Receipt {
                tree: "c".repeat(40),
                fingerprint: "not-a-sha".into(),
                millis: 123,
            }),
            reason: None,
        };
        record(&db, "invalid", &invalid, "now").unwrap();
        assert!(!verified(&db, "invalid").unwrap());
        assert_eq!(
            reason(&db, "invalid").unwrap().as_deref(),
            Some("verification receipt is invalid")
        );
        assert_eq!(
            reason(&db, "absent").unwrap().as_deref(),
            Some("no verification receipt recorded for this report")
        );
    }
}
