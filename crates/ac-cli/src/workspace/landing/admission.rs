use super::{generated, receipt, serial};
use crate::workspace::verify_receipt;
use rusqlite::Connection;
use serde_json::Value;
use std::path::Path;

pub(in crate::workspace) fn admissible(db: &Connection, report: &Value) -> Result<bool, String> {
    let mode = serial::mode(report);
    let Some(id) = report["id"].as_str() else {
        return Ok(false);
    };
    if mode.is_none() || !serial::gate_passed(db, id).map_err(|error| error.to_string())? {
        return Ok(false);
    }
    let verified = receipt::verified(db, id)?;
    Ok(generated::serial_entry(verified, mode.is_some(), &mode))
}

pub(super) fn record_receipt(
    db: &Connection,
    checkout: &Path,
    report: &str,
    commit: Option<&str>,
    at: &str,
) -> Result<(), String> {
    if receipt::recorded(db, report)? {
        return Ok(());
    }
    let admission = verify_receipt::admission(checkout, commit);
    receipt::record(db, report, &admission, at)
}

pub(in crate::workspace) fn verified(db: &Connection, report: &str) -> Result<bool, String> {
    receipt::verified(db, report)
}

pub(in crate::workspace) fn receipt_reason(
    db: &Connection,
    report: &str,
) -> Result<Option<String>, String> {
    receipt::reason(db, report)
}
