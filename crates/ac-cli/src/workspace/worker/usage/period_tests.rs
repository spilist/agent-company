use super::*;
use crate::workspace::worker::machines::limits;
use serde_json::json;
use std::fs;

#[test]
fn token_totals_keep_unknown_and_zero_apart() {
    let groups = vec![
        json!({"role":"main","owner":"main","cli":"claude","provider":"p","model":"m",
        "input":serde_json::Value::Null,"read":serde_json::Value::Null,"write":serde_json::Value::Null,
        "output":7,"at":1,"partial":true,"noncached":serde_json::Value::Null}),
    ];
    let (total, roles) = totals::summarize(&groups, &json!({"claude":[1,1,0]}), false);
    assert_eq!(total["value"], 7);
    assert_eq!(total["complete"], false);
    assert_eq!(roles[0]["role"], "main");
    assert_eq!(roles[0]["value"], 7);
    assert_eq!(roles[0]["complete"], false);
    assert_eq!(roles[1]["value"], serde_json::Value::Null);
    assert_eq!(roles[1]["complete"], false);

    let (zero, roles) = totals::summarize(&[], &json!({"claude":[1,0,0]}), false);
    assert_eq!(zero["value"], 0);
    assert_eq!(zero["complete"], true);
    assert!(
        roles
            .iter()
            .all(|r| r["value"] == 0 && r["complete"] == true)
    );

    let (missing, roles) = totals::summarize(&[], &json!({}), false);
    assert_eq!(missing["value"], serde_json::Value::Null);
    assert_eq!(missing["complete"], false);
    assert!(roles.iter().all(|r| r["value"].is_null()));

    let complete_groups = vec![
        json!({"role":"main","owner":"main","cli":"claude","provider":"p","model":"m",
        "input":4,"read":0,"write":0,"output":3,"at":1,"partial":false,"noncached":4}),
    ];
    let (blocked, roles) = totals::summarize(&complete_groups, &json!({"claude":[1,0,0]}), true);
    assert_eq!(blocked, json!({"value":7,"complete":false}));
    assert_eq!(roles[0], json!({"role":"main","value":7,"complete":false}));

    let (exact, roles) = totals::summarize(&complete_groups, &json!({"claude":[1,0,0]}), false);
    assert_eq!(exact, json!({"value":7,"complete":true}));
    assert_eq!(roles[0], json!({"role":"main","value":7,"complete":true}));

    let unread = totals::summarize(&complete_groups, &json!({"claude":[1,1,0]}), false).0;
    assert_eq!(unread, json!({"value":7,"complete":false}));
    let partial_read = totals::summarize(&complete_groups, &json!({"claude":[1,0,1]}), false).0;
    assert_eq!(partial_read, json!({"value":7,"complete":false}));
    let partial_field = vec![
        json!({"role":"main","owner":"main","cli":"claude","provider":"p","model":"m",
        "input":4,"read":0,"write":0,"output":3,"at":1,"partial":true,"noncached":4}),
    ];
    let marked = totals::summarize(&partial_field, &json!({"claude":[1,0,0]}), false).0;
    assert_eq!(marked, json!({"value":7,"complete":false}));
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
    fs::write(
        root.join("worker-peers.json"),
        json!({"peerbox":peer,"importedbox":imported}).to_string(),
    )?;
    let rows = limits::hosts(root, now - 3_600_000, now);
    let host = |name: &str| rows.iter().find(|r| r["host"] == name).unwrap();
    assert_eq!(rows.iter().filter(|r| r["local"] == true).count(), 1);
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
fn disabled_clis_show_their_reason_instead_of_a_quota_limit() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let now = machines::now();
    let survey = json!({"host":"localbox","checked_at":now,"agents":{
        "opencode":{"profile":"recognized","observer":true,"configured":false,"free":true,
            "quota":{"positive":false,"updated_at":now,"reset_at":now + 3_600_000}},
        "muse":{"profile":"recognized","observer":true,"configured":false,"quota":null}
    }});
    fs::write(
        root.join("worker-local.json"),
        json!([survey, []]).to_string(),
    )?;
    let rows = limits::hosts(root, now - 3_600_000, now);
    let limits = rows[0]["limits"].as_array().unwrap();
    let state = |cli: &str| limits.iter().find(|l| l["cli"] == cli).unwrap()["state"].clone();
    assert_eq!(
        state("opencode"),
        "Disabled, account mismatch or invalid model"
    );
    assert_eq!(state("muse"), "Disabled, account mismatch or invalid model");
    Ok(())
}

fn apply(root: &Path, key: &str, command: Value) -> Result<()> {
    let request = serde_json::from_value(json!({"actor":"commander","key":key,"command":command}))?;
    crate::workspace::store::apply(root, &request, "authenticated_workspace")?;
    Ok(())
}

#[test]
fn two_devices_and_one_real_delivery_match_independent_records() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    crate::workspace::store::initialize(root)?;
    let now = machines::now();
    let local = json!({"host":"localbox","checked_at":now,"agents":{"codex":{"profile":"recognized","observer":true,"configured":true,
        "quota":{"positive":true,"updated_at":now - 2*3_600_000,"reset_at":now + 3_600_000}}}});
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
    apply(
        root,
        "reg",
        json!({"operation":"register","session":"s1","engine":"claude","provider_session":"worker","label":"s1"}),
    )?;
    apply(
        root,
        "t-intent",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Track delivery.","session":null}),
    )?;
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let digest: String = db.query_row(
        "SELECT digest FROM workspace_comments WHERE id='t-intent'",
        [],
        |r| r.get(0),
    )?;
    let source = json!({"session":"ac.workspace","event":"t-intent","snapshot":digest});
    apply(
        root,
        "grant",
        json!({"operation":"grant","session":"s1","scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"fixture"}),
    )?;
    let commit = format!("{:040x}", 7);
    let head = format!("{:040x}", 8);
    let project = root.join(".claude/projects/test");
    fs::create_dir_all(&project)?;
    let accept_at = time::OffsetDateTime::from_unix_timestamp(((now - 60_000) / 1000) as i64)
        .map_err(|e| e.to_string())?
        .format(&time::format_description::well_known::Rfc3339)
        .map_err(|e| e.to_string())?;
    let stamp = time::OffsetDateTime::from_unix_timestamp((now / 1000) as i64)
        .map_err(|e| e.to_string())?
        .format(&time::format_description::well_known::Rfc3339)
        .map_err(|e| e.to_string())?;
    let log = json!({"timestamp":stamp,"sessionId":"worker","requestId":"req","type":"assistant",
        "message":{"id":"msg","model":"demo","usage":{"input_tokens":4,"cache_read_input_tokens":0,"cache_creation_input_tokens":0,"output_tokens":3}}});
    fs::write(project.join("worker.jsonl"), format!("{log}\n"))?;
    let journal = storage::database(&root.join("journal.sqlite3"))?;
    journal.execute_batch(
        "CREATE TABLE IF NOT EXISTS landing_progress(task TEXT PRIMARY KEY, report TEXT NOT NULL, status TEXT NOT NULL, review_commit TEXT, review_receipt TEXT);
         CREATE TABLE IF NOT EXISTS workspace_report_gates(report TEXT PRIMARY KEY, status TEXT NOT NULL, observation TEXT NOT NULL, recorded_at TEXT NOT NULL);",
    )?;
    let task = json!({
        "id":"delivered","state":{"phase":"accepted"},"repository":"app","latest_report":"r-delivered",
        "revisions":[{"consumer":"buyer"}],
        "reports":[{"id":"r-delivered","commit":commit}],
        "assessments":[{"consumer":"buyer","report":"r-delivered","recorded_at":accept_at,"verdict":"accept",
            "evidence":[{"reference":"reviewed files","observation":"Consumer observed the delivered result."}]}]
    });
    journal.execute("INSERT INTO missions VALUES('m','{}')", [])?;
    journal.execute(
        "INSERT INTO tasks VALUES(?,'m',?)",
        ["delivered", &task.to_string()],
    )?;
    journal.execute(
        "INSERT INTO landing_progress VALUES(?,?,'done',?,?)",
        [
            "delivered",
            "r-delivered",
            &head,
            r#"{"reference":"review","observation":"ok"}"#,
        ],
    )?;
    journal.execute(
        "INSERT INTO workspace_report_gates VALUES(?,'pass','ok','2026-12-19T00:00:01Z')",
        ["r-delivered"],
    )?;
    drop(journal);
    let report = summarize(root, root, 24)?;
    assert_eq!(report["tokens"], json!({"value":7,"complete":true}));
    let role = report["role_totals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["value"] == 7)
        .unwrap();
    assert_eq!(role["role"], "unknown");
    let devices = report["devices"].as_array().unwrap();
    let local = devices.iter().find(|d| d["local"] == true).unwrap();
    assert!(local.get("tokens").is_none());
    let peer = devices.iter().find(|d| d["host"] == "peerbox").unwrap();
    assert!(peer["tokens"].is_null());
    assert_eq!(peer["limits"][0]["state"], "at_limit");
    let outcomes = report["outcomes"].as_array().unwrap();
    assert_eq!(outcomes.len(), 1);
    assert_eq!(outcomes[0]["task"], "delivered");
    assert_eq!(outcomes[0]["counted"], true);
    assert_eq!(outcomes[0]["named"], false);
    assert_eq!(outcomes[0]["installed"], true);
    assert_eq!(outcomes[0]["reviewed"], true);
    assert_eq!(outcomes[0]["passed"], true);
    assert_eq!(outcomes[0]["reason"], serde_json::Value::Null);
    let one_hour = summarize(root, root, 1)?;
    let local = one_hour["devices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["local"] == true)
        .unwrap();
    assert_eq!(local["limits"][0]["in_period"], false);
    assert!(!report.to_string().contains("worker.jsonl"));
    Ok(())
}
