use super::*;
use crate::workspace::worker::machines::limits;
use serde_json::json;
use std::fs;

#[test]
fn token_totals_keep_unknown_and_zero_apart() {
    let group = |noncached: Value, partial: bool| {
        vec![
            json!({"role":"main","owner":"main","noncached":noncached,"output":3,"partial":partial}),
        ]
    };
    let full = || group(json!(4), false);
    let read = |missing: u8, partial: u8| json!({"claude":[1,missing,partial]});
    for (groups, coverage, blocked, main, unused) in [
        (full(), read(0, 0), false, (Some(7), true), (Some(0), true)),
        (full(), read(0, 0), true, (Some(7), false), (None, false)),
        (full(), read(1, 0), false, (Some(7), false), (None, false)),
        (full(), read(0, 1), false, (Some(7), false), (None, false)),
        (
            group(json!(4), true),
            read(0, 0),
            false,
            (Some(7), false),
            (Some(0), true),
        ),
        (
            group(Value::Null, false),
            read(0, 0),
            false,
            (Some(3), false),
            (Some(0), true),
        ),
        (vec![], read(0, 0), false, (Some(0), true), (Some(0), true)),
        (vec![], json!({}), false, (None, false), (None, false)),
    ] {
        let (total, roles) = totals::summarize(&groups, &coverage, blocked);
        let said =
            |(value, complete): (Option<u64>, bool)| json!({"value":value,"complete":complete});
        assert_eq!(total, said(main), "{groups:?} {coverage} {blocked}");
        let named = ["main", "worker", "subagent", "unknown"];
        for (role, (name, (value, complete))) in roles
            .iter()
            .zip(named.into_iter().zip([main, unused, unused, unused]))
        {
            assert_eq!(
                *role,
                json!({"role":name,"value":value,"complete":complete})
            );
        }
    }
}

#[test]
fn devices_union_local_peers_and_imported_surveys_without_zero_fill() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let now = machines::now();
    let survey = |host: &str, checked_at: u64, quota: Value| json!({"host":host,"checked_at":checked_at,"agents":{"codex":{"profile":"recognized","observer":true,"configured":true,"quota":quota}}});
    let local = survey(
        "localbox",
        now,
        json!({"positive":true,"updated_at":now - 2*3_600_000,"reset_at":now + 3_600_000}),
    );
    fs::write(
        root.join("worker-local.json"),
        json!([local, ["peerbox", "unseenbox"]]).to_string(),
    )?;
    let peer = survey(
        "peerbox",
        now - 1000,
        json!({"positive":false,"updated_at":now - 1000,"reset_at":now + 3_600_000}),
    );
    let imported = survey(
        "importedbox",
        now - 1000,
        json!({"positive":true,"updated_at":now - 1000,"reset_at":now + 3_600_000}),
    );
    let old = survey(
        "oldbox",
        now - 1_200_001,
        json!({"positive":true,"updated_at":now - 1_199_999,"reset_at":now + 3_600_000}),
    );
    let unsupported = json!({"host":"newbox","checked_at":now,"agents":{},"future":"unknown"});
    fs::write(
        root.join("worker-peers.json"),
        json!({"peerbox":peer,"importedbox":imported,"oldbox":old,"newbox":unsupported,"localbox":local}).to_string(),
    )?;
    let rows = limits::hosts(root, now - 3_600_000, now);
    let host = |name: &str| rows.iter().find(|r| r["host"] == name).unwrap();
    assert_eq!(rows.len(), 6, "the local machine is never also a peer");
    assert_eq!(rows.iter().filter(|r| r["local"] == true).count(), 1);
    assert_eq!(host("oldbox")["fresh"], false);
    assert_eq!(host("oldbox")["limits"][0]["state"], "expired");
    assert_eq!(host("newbox")["checked_at"], serde_json::Value::Null);
    assert_eq!(host("localbox")["limits"][0]["state"], "expired");
    assert_eq!(host("localbox")["limits"][0]["in_period"], false);
    assert_eq!(host("peerbox")["limits"][0]["state"], "at_limit");
    assert!(host("peerbox")["limits"][0].get("positive").is_none());
    assert_eq!(host("peerbox")["limits"][0]["in_period"], true);
    assert_eq!(host("importedbox")["limits"][0]["state"], "available");
    assert_eq!(host("unseenbox")["checked_at"], serde_json::Value::Null);
    assert_eq!(host("unseenbox")["limits"], json!([]));
    let dir = tempfile::tempdir()?;
    fs::write(
        dir.path().join("worker-peers.json"),
        json!({"importedbox":survey("importedbox", now, json!(null))}).to_string(),
    )?;
    let rows = limits::hosts(dir.path(), now - 3_600_000, now);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["local"], true);
    assert!(rows[0]["host"].is_null());
    assert_eq!(rows[1]["host"], "importedbox");
    assert_eq!(rows[1]["limits"][0]["state"], "unknown");
    Ok(())
}

#[test]
fn a_report_joins_the_tokens_devices_and_outcomes_of_its_period() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let now = machines::now();
    let apply = super::tests::journal(root);
    super::tests::register(&apply, &[("s1", "claude", "worker")]);
    super::tests::grant(&apply, &super::tests::source(root), "s1");
    let quota = json!({"positive":true,"updated_at":now - 2*3_600_000,"reset_at":now + 3_600_000});
    let local = json!({"host":"localbox","checked_at":now,"agents":{"codex":{"profile":"recognized","observer":true,"configured":true,"quota":quota}}});
    fs::write(
        root.join("worker-local.json"),
        json!([local, ["peerbox"]]).to_string(),
    )?;
    let peer = json!({"host":"peerbox","checked_at":now - 1000,"agents":{"claude":{"profile":"recognized","observer":true,"configured":true,
        "quota":{"positive":false,"updated_at":now - 1000,"reset_at":now + 3_600_000}}}});
    fs::write(
        root.join("worker-peers.json"),
        json!({"peerbox":peer}).to_string(),
    )?;
    let stamp = |at: u64| {
        time::OffsetDateTime::from_unix_timestamp((at / 1000) as i64)
            .unwrap()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap()
    };
    let project = root.join(".claude/projects/test");
    fs::create_dir_all(&project)?;
    let log = json!({"timestamp":stamp(now - 5_000),"sessionId":"worker","requestId":"req","type":"assistant",
        "message":{"id":"msg","model":"demo","usage":{"input_tokens":4,"cache_read_input_tokens":0,"cache_creation_input_tokens":0,"output_tokens":3}}});
    fs::write(project.join("worker.jsonl"), format!("{log}\n"))?;
    let task = json!({"id":"delivered","state":{"phase":"accepted"},"repository":"app","latest_report":"r",
        "revisions":[{"consumer":"buyer"}],"reports":[{"id":"r","commit":"7".repeat(40)}],
        "assessments":[{"consumer":"buyer","report":"r","recorded_at":stamp(now - 60_000),"verdict":"accept",
            "evidence":[{"reference":"reviewed files","observation":"Consumer observed the delivered result."}]}]});
    let journal = storage::database(&root.join("journal.sqlite3"))?;
    journal.execute_batch(&format!(
        "CREATE TABLE IF NOT EXISTS landing_progress(task TEXT PRIMARY KEY, report TEXT NOT NULL, status TEXT NOT NULL, review_commit TEXT, review_receipt TEXT);
         CREATE TABLE IF NOT EXISTS workspace_report_gates(report TEXT PRIMARY KEY, status TEXT NOT NULL, observation TEXT NOT NULL, recorded_at TEXT NOT NULL);
         INSERT INTO missions VALUES('m','{{}}');
         INSERT INTO tasks VALUES('delivered','m','{task}');
         INSERT INTO landing_progress VALUES('delivered','r','done','{}','{{\"reference\":\"review\",\"observation\":\"ok\"}}');
         INSERT INTO workspace_report_gates VALUES('r','pass','ok','2026-12-19T00:00:01Z');",
        "8".repeat(40)
    ))?;
    for (hours, in_period) in [(24, true), (1, false)] {
        let report = summarize(root, root, hours)?;
        assert_eq!(report["tokens"], json!({"value":7,"complete":true}));
        let unknown = json!({"role":"unknown","value":7,"complete":true});
        assert_eq!(report["role_totals"][3], unknown);
        assert_eq!(report["outcomes"].as_array().unwrap().len(), 1);
        assert_eq!(report["outcomes"][0]["counted"], true);
        let devices = report["devices"].as_array().unwrap();
        let host = |name: &str| devices.iter().find(|d| d["host"] == name).unwrap();
        assert!(host("localbox").get("tokens").is_none());
        assert_eq!(host("localbox")["limits"][0]["in_period"], in_period);
        assert_eq!(host("peerbox")["tokens"], Value::Null);
        assert_eq!(host("peerbox")["limits"][0]["state"], "at_limit");
        assert!(!report.to_string().contains("worker.jsonl"));
    }
    Ok(())
}
