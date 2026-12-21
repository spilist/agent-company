use super::super::verify_environment::{EnvironmentFields, Scope};
use super::super::verify_receipt::{Admission, Receipt};
use rusqlite::{Connection, OptionalExtension, params};

const TABLE: &str = "workspace_verification_receipts";
const MISSING: &str = "no verification receipt recorded for this report";
const OUTDATED: &str = "verification receipt predates the environment descriptor; rerun `cargo xtask verify` and submit a new report";
const NO_ENVIRONMENT: &str = "report has no expected verification environment; report again with the current ac CLI or include gate.environment";
const MISMATCH: &str = "verification receipt environment does not match the report's expected environment; rerun `cargo xtask verify` in the current environment and submit a new report";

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

fn stored_environment(receipt: &Receipt) -> String {
    format!("{}\n{}", receipt.scope, receipt.fingerprint)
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
    let fingerprint = admission.receipt.as_ref().map(stored_environment);
    db.execute(
        "INSERT OR REPLACE INTO workspace_verification_receipts(report,commit_oid,tree,fingerprint,millis,reason,recorded_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![
            report,
            commit,
            admission.tree.as_deref(),
            fingerprint,
            millis,
            admission.reason.as_deref(),
            recorded_at,
        ],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

fn parse_stored(text: &str) -> Result<(Scope, &str), String> {
    let (scope, fingerprint) = text
        .split_once('\n')
        .ok_or("stored verification receipt has no scope")?;
    if fingerprint.len() != 64
        || !fingerprint
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err("stored verification receipt digest is invalid".into());
    }
    Ok((Scope::parse(scope)?, fingerprint))
}

pub(super) fn verified(
    db: &Connection,
    report: &str,
    commit: &str,
    expected: Option<&str>,
) -> Result<bool, String> {
    if !has_commit_column(db)? {
        return Ok(false);
    }
    let Some(expected_text) = expected else {
        return Ok(false);
    };
    let Ok(expected_fields) = EnvironmentFields::parse(expected_text) else {
        return Ok(false);
    };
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
            let tree_ok = super::super::verify_receipt::is_oid(&tree);
            let millis_ok = u64::try_from(millis).is_ok_and(|millis| millis > 0);
            if !tree_ok || !millis_ok {
                false
            } else if let Ok((scope, digest)) = parse_stored(&fingerprint) {
                digest == expected_fields.scope_digest(scope)
            } else {
                false
            }
        }
        _ => false,
    })
}

pub(super) fn reason(
    db: &Connection,
    report: &str,
    commit: &str,
    expected: Option<&str>,
) -> Result<Option<String>, String> {
    if !has_commit_column(db)? {
        return Ok(Some(MISSING.into()));
    }
    let row = db
        .query_row(
            "SELECT commit_oid,tree,fingerprint,reason FROM workspace_verification_receipts WHERE report=?1",
            [report],
            |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                ))
            },
        )
        .optional()
        .map_err(|error| error.to_string())?;
    Ok(match row {
        Some((Some(stored), tree, fingerprint, reason)) if stored == commit => {
            if let Some(reason) = reason {
                Some(reason)
            } else if tree.is_none_or(|tree| !super::super::verify_receipt::is_oid(&tree)) {
                Some("verification receipt is invalid".into())
            } else if let Some(fingerprint) = fingerprint.as_deref()
                && let Ok((scope, digest)) = parse_stored(fingerprint)
            {
                match expected {
                    None => Some(NO_ENVIRONMENT.into()),
                    Some(expected) => match EnvironmentFields::parse(expected) {
                        Err(error) => Some(format!(
                            "report's expected verification environment is invalid: {error}"
                        )),
                        Ok(expected_fields) if digest != expected_fields.scope_digest(scope) => {
                            Some(MISMATCH.into())
                        }
                        Ok(_) => None,
                    },
                }
            } else if fingerprint.as_deref().is_some_and(|fingerprint| {
                fingerprint.len() == 64
                    && fingerprint
                        .bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            }) {
                Some(OUTDATED.into())
            } else {
                Some("verification receipt is invalid".into())
            }
        }
        Some((Some(_), _, _, _)) => Some(MISSING.into()),
        Some((None, _, _, _)) => Some(OUTDATED.into()),
        _ => Some(MISSING.into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::verify_environment::EnvironmentFields;
    use crate::workspace::verify_receipt::Receipt;

    fn fields() -> EnvironmentFields {
        EnvironmentFields {
            os: "linux".into(),
            arch: "x86_64".into(),
            rustc: "1.100.1".into(),
            cargo: "1.100.1".into(),
            node: "26.14.0".into(),
            npm: "11.21.3".into(),
            lake: "4.36.0".into(),
            playwright: "1.65.2".into(),
            awiki: "0.8.0".into(),
            shear: "1.14.1".into(),
            deny: "0.22.3".into(),
            elan: "4.5.0".into(),
            tlc: "aaaaaaaaaaaaaaaa".into(),
            nose: "bbbbbbbbbbbbbbbb".into(),
            env: "cccccccccccccccc".into(),
            bwrap: "0.6.1".into(),
            strace: "5.16".into(),
            java: "17.0.21.1".into(),
            chromium: "d".repeat(64),
        }
    }

    fn db() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE workspace_verification_receipts (report TEXT PRIMARY KEY, commit_oid TEXT, tree TEXT, fingerprint TEXT, millis INTEGER, reason TEXT, recorded_at TEXT NOT NULL);",
        )
        .unwrap();
        db
    }

    #[test]
    fn only_a_valid_exact_commit_and_environment_receipt_admits_and_a_refusal_keeps_its_reason() {
        let db = db();
        let tree = "a".repeat(40);
        let commit = "c".repeat(40);
        let other = "d".repeat(40);
        let fields = fields();
        let expected = fields.canonical();
        let receipt = Receipt {
            tree: tree.clone(),
            millis: 123,
            fingerprint: fields.scope_digest(Scope::Full),
            scope: "full".into(),
        };
        let valid = Admission {
            tree: Some(tree.clone()),
            receipt: Some(receipt.clone()),
            reason: None,
        };
        record(&db, "valid", Some(&commit), &valid, "now").unwrap();
        assert!(verified(&db, "valid", &commit, Some(&expected)).unwrap());
        assert!(!verified(&db, "valid", &commit, None).unwrap());
        assert!(!verified(&db, "valid", &other, Some(&expected)).unwrap());
        let mut stale = fields.clone();
        stale.playwright = "1.65.1".into();
        assert!(!verified(&db, "valid", &commit, Some(&stale.canonical())).unwrap());
        assert_eq!(
            reason(&db, "valid", &commit, Some(&stale.canonical()))
                .unwrap()
                .as_deref(),
            Some(MISMATCH)
        );
        assert_eq!(
            reason(&db, "valid", &other, Some(&expected))
                .unwrap()
                .as_deref(),
            Some(MISSING)
        );
        let refused = Admission {
            tree: Some(tree.clone()),
            receipt: None,
            reason: Some("no verification marker for tree aaaaaaaaaaaa".into()),
        };
        record(&db, "refused", Some(&commit), &refused, "now").unwrap();
        assert!(!verified(&db, "refused", &commit, Some(&expected)).unwrap());
        assert_eq!(
            reason(&db, "refused", &commit, Some(&expected))
                .unwrap()
                .as_deref(),
            Some("no verification marker for tree aaaaaaaaaaaa")
        );
        assert_eq!(
            reason(&db, "absent", &commit, Some(&expected))
                .unwrap()
                .as_deref(),
            Some(MISSING)
        );
    }

    #[test]
    fn an_old_receipt_table_or_row_reads_as_unverified_with_a_reverify_reason() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE workspace_verification_receipts (report TEXT PRIMARY KEY, tree TEXT, fingerprint TEXT, millis INTEGER, reason TEXT, recorded_at TEXT NOT NULL);",
        )
        .unwrap();
        assert!(!verified(&db, "r", &"c".repeat(40), None).unwrap());
        assert_eq!(
            reason(&db, "r", &"c".repeat(40), None).unwrap().as_deref(),
            Some(MISSING)
        );
        let db = super::tests::db();
        db.execute(
            "INSERT INTO workspace_verification_receipts VALUES('old',?1,?2,?3,123,NULL,'now')",
            params!["c".repeat(40), "a".repeat(40), "b".repeat(64)],
        )
        .unwrap();
        assert!(!verified(&db, "old", &"c".repeat(40), Some(&fields().canonical())).unwrap());
        assert_eq!(
            reason(&db, "old", &"c".repeat(40), Some(&fields().canonical()))
                .unwrap()
                .as_deref(),
            Some(OUTDATED)
        );
    }
}
