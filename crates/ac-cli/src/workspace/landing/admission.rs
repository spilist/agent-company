use super::{generated, receipt, serial};
use crate::workspace::{types::Command, verify_receipt};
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

pub(in crate::workspace) fn record_receipt(
    db: &Connection,
    checkout: &Path,
    report: &str,
    commit: Option<&str>,
    at: &str,
) -> Result<(), String> {
    if receipt::verified(db, report)? {
        return Ok(());
    }
    let admission = verify_receipt::admission(checkout, commit);
    receipt::record(db, report, &admission, at)
}

pub(in crate::workspace) fn record_store_report(
    db: &Connection,
    key: &str,
    command: &Command,
    at: &str,
) -> crate::workspace::Result<()> {
    if let Command::Report {
        commit,
        gate,
        evidence,
        ..
    } = command
        && serial::enabled()
        && evidence.iter().any(|e| e.reference == "ac:queue")
        && gate
            .as_ref()
            .is_some_and(|g| g.status == crate::journal::GateStatus::Pass)
    {
        let checkout = serial::checkout()?;
        record_receipt(db, &checkout, &format!("ws-{key}"), commit.as_deref(), at)?;
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    use std::{fs, process::Command};

    fn git(repo: &Path, args: &[&str]) -> String {
        let output = Command::new("git")
            .current_dir(repo)
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    #[test]
    fn a_refusal_is_rechecked_until_the_tree_marker_appears() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        git(repo, &["init", "-qb", "main"]);
        git(repo, &["config", "user.name", "Worker"]);
        git(
            repo,
            &["config", "user.email", concat!("worker@", "example.test")],
        );
        fs::write(repo.join("file"), "base").unwrap();
        git(repo, &["add", "file"]);
        git(repo, &["commit", "-qm", "base"]);
        let commit = git(repo, &["rev-parse", "HEAD"]);
        let tree = git(repo, &["rev-parse", "HEAD^{tree}"]);
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE workspace_verification_receipts (report TEXT PRIMARY KEY, tree TEXT, fingerprint TEXT, millis INTEGER, reason TEXT, recorded_at TEXT NOT NULL);",
        )
        .unwrap();
        record_receipt(&db, repo, "report-1", Some(&commit), "now").unwrap();
        assert!(!verified(&db, "report-1").unwrap());
        assert!(
            receipt_reason(&db, "report-1")
                .unwrap()
                .unwrap()
                .contains("no verification marker")
        );
        let receipts = repo.join(".git/ac-verify/receipts");
        fs::create_dir_all(&receipts).unwrap();
        fs::write(
            receipts.join(&tree),
            format!("{tree}\n{}\n123\n", "a".repeat(64)),
        )
        .unwrap();
        record_receipt(&db, repo, "report-1", Some(&commit), "later").unwrap();
        assert!(verified(&db, "report-1").unwrap());
    }
}
