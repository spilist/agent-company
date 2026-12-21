use super::{generated, receipt, serial};
use crate::workspace::{types::Command, verify_receipt};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use std::path::Path;

#[derive(Debug)]
pub(in crate::workspace) struct ReceiptLookup {
    pub report: String,
    pub commit: Option<String>,
    pub environment: Option<String>,
    pub admission: verify_receipt::Admission,
}

pub(in crate::workspace) fn observe(
    checkout: &Path,
    report: &str,
    commit: Option<&str>,
    expected_environment: Option<&str>,
) -> ReceiptLookup {
    ReceiptLookup {
        report: report.to_owned(),
        commit: commit.map(str::to_owned),
        environment: expected_environment.map(str::to_owned),
        admission: verify_receipt::admission(checkout, commit, expected_environment),
    }
}

pub(in crate::workspace) fn expected_environment(db: &Connection, report: &str) -> Option<String> {
    let key = report.strip_prefix("ws-")?;
    let request: Option<String> = db
        .query_row(
            "SELECT request FROM workspace_requests WHERE key=?1",
            [key],
            |row| row.get(0),
        )
        .optional()
        .ok()
        .flatten();
    let value: Value = serde_json::from_str(&request?).ok()?;
    if value["command"]["operation"] != "report" {
        return None;
    }
    value["command"]["gate"]["environment"]
        .as_str()
        .map(str::to_owned)
}

fn exact_report(db: &Connection, report: &str, commit: Option<&str>) -> Result<bool, String> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM tasks t, json_each(t.document,'$.reports') r WHERE json_extract(r.value,'$.id')=?1 AND json_extract(r.value,'$.commit') IS ?2)",
        params![report, commit],
        |row| row.get(0),
    )
    .map_err(|error| error.to_string())
}

pub(in crate::workspace) fn record_lookup(
    db: &Connection,
    lookup: &ReceiptLookup,
    at: &str,
) -> Result<bool, String> {
    if let Some(commit) = lookup.commit.as_deref()
        && receipt::verified(db, &lookup.report, commit, lookup.environment.as_deref())?
    {
        return Ok(false);
    }
    if !exact_report(db, &lookup.report, lookup.commit.as_deref())? {
        return Ok(false);
    }
    receipt::record(
        db,
        &lookup.report,
        lookup.commit.as_deref(),
        &lookup.admission,
        at,
    )?;
    Ok(true)
}

pub(in crate::workspace) fn store_lookup(
    key: &str,
    command: &Command,
) -> crate::workspace::Result<Option<ReceiptLookup>> {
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
        let expected = gate.as_ref().and_then(|g| g.environment.as_deref());
        return Ok(Some(observe(
            &checkout,
            &format!("ws-{key}"),
            commit.as_deref(),
            expected,
        )));
    }
    Ok(None)
}

pub(in crate::workspace) fn lookup_targets(
    tx: &Connection,
) -> Result<Vec<(String, String, Option<String>)>, String> {
    let mut targets = Vec::new();
    let mut rows = tx
        .prepare(
            "SELECT document FROM tasks WHERE json_extract(document,'$.state.phase')='reported'",
        )
        .map_err(|error| error.to_string())?;
    for row in rows
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|error| error.to_string())?
    {
        let document = row.map_err(|error| error.to_string())?;
        let task: Value = serde_json::from_str(&document).map_err(|error| error.to_string())?;
        if super::supervisor::task_repository(tx, &task)
            .ok()
            .as_deref()
            != Some("ac")
        {
            continue;
        }
        let (Some(id), Some(report)) = (task["id"].as_str(), task["latest_report"].as_str()) else {
            continue;
        };
        let Some(item) = task["reports"].as_array().and_then(|reports| {
            reports
                .iter()
                .find(|item| item["id"] == report && item["outcome"] == "delivered")
        }) else {
            continue;
        };
        let Some(commit) = item["commit"].as_str() else {
            continue;
        };
        let legacy: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM landing_progress WHERE task=?1 AND report=?2)",
                [id, report],
                |r| r.get(0),
            )
            .map_err(|error| error.to_string())?;
        if legacy
            || !serial::gate_passed(tx, report).map_err(|error| error.to_string())?
            || serial::mode(item).is_none()
        {
            continue;
        }
        if verified(tx, report, commit)? {
            continue;
        }
        targets.push((
            report.to_owned(),
            commit.to_owned(),
            expected_environment(tx, report),
        ));
    }
    Ok(targets)
}

pub(in crate::workspace) fn admissible(db: &Connection, report: &Value) -> Result<bool, String> {
    let mode = serial::mode(report);
    let Some(id) = report["id"].as_str() else {
        return Ok(false);
    };
    let Some(commit) = report["commit"].as_str() else {
        return Ok(false);
    };
    if mode.is_none() || !serial::gate_passed(db, id).map_err(|error| error.to_string())? {
        return Ok(false);
    }
    let expected = expected_environment(db, id);
    let verified = receipt::verified(db, id, commit, expected.as_deref())?;
    Ok(generated::serial_entry(verified, mode.is_some(), &mode))
}

pub(in crate::workspace) fn verified(
    db: &Connection,
    report: &str,
    commit: &str,
) -> Result<bool, String> {
    let expected = expected_environment(db, report);
    receipt::verified(db, report, commit, expected.as_deref())
}

pub(in crate::workspace) fn receipt_reason(
    db: &Connection,
    report: &str,
    commit: &str,
) -> Result<Option<String>, String> {
    let expected = expected_environment(db, report);
    receipt::reason(db, report, commit, expected.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    use serde_json::json;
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

    fn db() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE tasks (id TEXT PRIMARY KEY, document TEXT NOT NULL);
             CREATE TABLE workspace_requests (key TEXT PRIMARY KEY, request TEXT NOT NULL, receipt TEXT NOT NULL);
             CREATE TABLE workspace_report_gates (report TEXT PRIMARY KEY, status TEXT NOT NULL, observation TEXT NOT NULL, recorded_at TEXT NOT NULL);
             CREATE TABLE workspace_verification_receipts (report TEXT PRIMARY KEY, commit_oid TEXT, tree TEXT, fingerprint TEXT, millis INTEGER, reason TEXT, recorded_at TEXT NOT NULL);",
        )
        .unwrap();
        db
    }

    fn env_fields() -> crate::workspace::verify_environment::EnvironmentFields {
        crate::workspace::verify_environment::EnvironmentFields {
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
            tlc: "936a262061c91469".into(),
            nose: "bbbbbbbbbbbbbbbb".into(),
            env: "cccccccccccccccc".into(),
            bwrap: "0.6.1".into(),
            strace: "5.16".into(),
            java: "17.0.21.1".into(),
            chromium: "d".repeat(64),
        }
    }

    fn pins_rs() -> &'static str {
        "pub const AWIKI: &str = \"0.8.0\";\npub const SHEAR: &str = \"1.14.1\";\npub const DENY: &str = \"0.22.3\";\npub const ELAN: &str = \"4.5.0\";\npub const TLC: &str = \"1.7.4\";\nconst TLC_SHA: &str = \"936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88\";\n"
    }

    fn repo() -> (tempfile::TempDir, String, String) {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        git(repo, &["init", "-qb", "main"]);
        git(repo, &["config", "user.name", "Worker"]);
        git(
            repo,
            &["config", "user.email", concat!("worker@", "example.test")],
        );
        fs::write(
            repo.join("rust-toolchain.toml"),
            "[toolchain]\nchannel = \"1.100.1\"\n",
        )
        .unwrap();
        fs::write(repo.join("lean-toolchain"), "leanprover/lean4:v4.36.0\n").unwrap();
        fs::write(repo.join(".node-version"), "26.14.0\n").unwrap();
        fs::create_dir_all(repo.join("web")).unwrap();
        fs::write(
            repo.join("web/package.json"),
            "{\"devDependencies\":{\"@playwright/test\":\"1.65.2\"}}",
        )
        .unwrap();
        fs::create_dir_all(repo.join("tools/xtask")).unwrap();
        fs::write(repo.join("tools/xtask/pins.rs"), pins_rs()).unwrap();
        git(repo, &["add", "."]);
        git(repo, &["commit", "-qm", "base"]);
        let commit = git(repo, &["rev-parse", "HEAD"]);
        let tree = git(repo, &["rev-parse", "HEAD^{tree}"]);
        (dir, commit, tree)
    }

    fn store_report(db: &Connection, report: &str, commit: &str, expected: &str) {
        let document = json!({"reports":[{"id":report,"commit":commit,"outcome":"delivered","evidence":[{"reference":"ac:queue","observation":"routine"}]}]});
        db.execute(
            "INSERT INTO tasks(id,document) VALUES(?1,?2)",
            params![report, document.to_string()],
        )
        .unwrap();
        db.execute(
            "INSERT INTO workspace_report_gates VALUES(?1,'pass','verified','now')",
            [report],
        )
        .unwrap();
        let request = json!({"key":report.strip_prefix("ws-").unwrap(),"actor":"worker-a","command":{"operation":"report","gate":{"status":"pass","observation":"verified","environment":expected}}});
        db.execute(
            "INSERT INTO workspace_requests(key,request,receipt) VALUES(?1,?2,'{}')",
            params![report.strip_prefix("ws-").unwrap(), request.to_string()],
        )
        .unwrap();
    }

    fn write_receipt(repo: &Path, tree: &str, expected: &str) {
        let receipts = repo.join(".git/ac-verify/receipts");
        fs::create_dir_all(&receipts).unwrap();
        let fields = crate::workspace::verify_environment::EnvironmentFields::parse(expected)
            .expect("valid fixture environment");
        fs::write(
            receipts.join(format!(
                "{tree}-{}",
                fields.scope_digest(crate::workspace::verify_environment::Scope::Full)
            )),
            format!(
                "{tree}\n{}\n123\n",
                fields.scope_digest(crate::workspace::verify_environment::Scope::Full)
            ),
        )
        .unwrap();
    }

    #[test]
    fn a_refusal_is_rechecked_until_the_tree_marker_appears() {
        let (dir, commit, tree) = repo();
        let repo = dir.path();
        let db = db();
        let expected = env_fields().canonical();
        store_report(&db, "ws-report-1", &commit, &expected);
        let first = observe(repo, "ws-report-1", Some(&commit), Some(&expected));
        assert!(record_lookup(&db, &first, "now").unwrap());
        assert!(!verified(&db, "ws-report-1", &commit).unwrap());
        assert!(
            receipt_reason(&db, "ws-report-1", &commit)
                .unwrap()
                .unwrap()
                .contains("no verification marker")
        );
        write_receipt(repo, &tree, &expected);
        let second = observe(repo, "ws-report-1", Some(&commit), Some(&expected));
        assert!(record_lookup(&db, &second, "later").unwrap());
        assert!(verified(&db, "ws-report-1", &commit).unwrap());
        let report = json!({"id":"ws-report-1","commit":commit,"evidence":[{"reference":"ac:queue","observation":"routine"}]});
        assert!(admissible(&db, &report).unwrap());
        let changed = json!({"id":"ws-report-1","commit":"d".repeat(40),"evidence":[{"reference":"ac:queue","observation":"routine"}]});
        assert!(!admissible(&db, &changed).unwrap());
    }

    #[test]
    fn an_exact_commit_pair_is_required_and_a_valid_receipt_is_not_overwritten_by_a_refusal() {
        let (dir, commit, tree) = repo();
        let repo = dir.path();
        let db = db();
        let expected = env_fields().canonical();
        store_report(&db, "ws-report-1", &commit, &expected);
        write_receipt(repo, &tree, &expected);
        let valid = observe(repo, "ws-report-1", Some(&commit), Some(&expected));
        assert!(record_lookup(&db, &valid, "now").unwrap());
        assert!(verified(&db, "ws-report-1", &commit).unwrap());
        let refusal = ReceiptLookup {
            report: "ws-report-1".into(),
            commit: Some(commit.clone()),
            environment: Some(expected.clone()),
            admission: verify_receipt::Admission {
                tree: Some(tree),
                receipt: None,
                reason: Some("stale refusal".into()),
            },
        };
        assert!(!record_lookup(&db, &refusal, "later").unwrap());
        assert!(verified(&db, "ws-report-1", &commit).unwrap());
        let wrong = ReceiptLookup {
            report: "ws-report-1".into(),
            commit: Some("e".repeat(40)),
            environment: Some(expected),
            admission: valid.admission.clone(),
        };
        assert!(!record_lookup(&db, &wrong, "later").unwrap());
        assert!(!verified(&db, "ws-report-1", &"e".repeat(40)).unwrap());
    }
}
