//! Acceptance dates come from the journal. A completed landing confirms
//! installation of that report, but does not date it or classify a user benefit.
use super::{Connection, Path, Result, Value, json, rules, storage};
use crate::workspace::{landing::oid, task_time::timestamp};
use std::collections::HashMap;

pub(super) fn read(root: &Path, since: u64, now: u64) -> Result<Vec<Value>> {
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let mains = crate::workspace::lifecycle::Mains::read(&db)?;
    outcomes(&db, &mains, since, now)
}

fn consumer_evidence(assessment: &Value) -> (bool, Option<String>) {
    let mut confirmed = false;
    let mut named = None;
    for entry in assessment["evidence"].as_array().into_iter().flatten() {
        let reference = entry["reference"].as_str().unwrap_or_default().trim();
        let observation = entry["observation"].as_str().unwrap_or_default().trim();
        if reference.is_empty() || observation.is_empty() {
            continue;
        }
        confirmed = true;
        if let Some(name) = reference.strip_prefix("ac:product:") {
            let name = name.trim();
            if !name.is_empty() {
                named = Some(name.to_owned());
            }
        }
    }
    (confirmed, named)
}

fn outcomes(
    db: &Connection,
    mains: &crate::workspace::lifecycle::Mains,
    since: u64,
    now: u64,
) -> Result<Vec<Value>> {
    let has_queue: bool = db.query_row(
        "SELECT count(*)=2 FROM pragma_table_info('landing_progress')
        WHERE name IN ('review_commit','review_receipt')",
        [],
        |r| r.get(0),
    )?;
    let mut installs = std::collections::HashMap::new();
    if has_queue {
        let mut stmt=db.prepare("SELECT task,report,review_commit,review_receipt FROM landing_progress WHERE status='done'")?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            let key = (r.get::<_, String>(0)?, r.get::<_, String>(1)?);
            let head = r.get::<_, Option<String>>(2)?.unwrap_or_default();
            let receipt = r.get::<_, Option<String>>(3)?.unwrap_or_default();
            let reviewed = serde_json::from_str::<Value>(&receipt)
                .ok()
                .is_some_and(|v| {
                    ["reference", "observation"]
                        .iter()
                        .all(|k| v[k].as_str().is_some_and(|s| !s.trim().is_empty()))
                });
            installs.insert(key, (head, reviewed));
        }
    }
    let mut stmt = db.prepare(
        "SELECT id,document->>'$.assessments[#-1].recorded_at' FROM tasks WHERE document->>'$.state.phase'='accepted'",
    )?;
    let mut rows = stmt.query([])?;
    let mut order = Vec::new();
    while let Some(row) = rows.next()? {
        if let Some(at) = row
            .get::<_, Option<String>>(1)?
            .as_deref()
            .and_then(timestamp)
        {
            order.push((at, row.get::<_, String>(0)?));
        }
    }
    order.sort_unstable();
    let mut read = db.prepare("SELECT document FROM tasks WHERE id=?")?;
    let mut deliveries: HashMap<(String, String), String> = HashMap::new();
    let mut names: HashMap<(String, String), String> = HashMap::new();
    let mut results = Vec::new();
    for (instant, task_id) in order {
        let Ok(at) = u64::try_from(instant.unix_timestamp_nanos() / 1_000_000) else {
            continue;
        };
        if at > now {
            break;
        }
        let task: Value =
            serde_json::from_str(&read.query_row([task_id], |r| r.get::<_, String>(0))?)?;
        let assessments = task["assessments"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        let Some(a) = assessments.last().filter(|a| a["verdict"] == "accept") else {
            continue;
        };
        let id = task["id"].as_str().ok_or("missing task")?;
        let report = a["report"].as_str().unwrap_or_default();
        let r = task["reports"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|r| r["id"] == report)
            .unwrap_or(&Value::Null);
        let revision = task["revisions"]
            .as_array()
            .and_then(|revs| revs.last())
            .unwrap_or(&Value::Null);
        // The judge held the task's seat, which follows the main role (Lean `seated`).
        let accepted = a["consumer"].as_str().is_some_and(|judge| {
            mains.seated(judge, revision["consumer"].as_str().unwrap_or_default())
        });
        let commit = r["commit"].as_str().unwrap_or_default();
        let linked = task["latest_report"] == report && oid(commit);
        let landing = installs.get(&(id.to_owned(), report.to_owned()));
        let installed = landing.is_some() && linked;
        let reviewed = landing.is_some_and(|(head, receipt)| *receipt && oid(head));
        let head = landing.map_or("", |(h, _)| h);
        let passed = crate::workspace::landing::serial::gate_passed(db, report)?;
        let product = match task["repository"].as_str() {
            Some(slug) => slug.to_owned(),
            None => crate::workspace::landing::supervisor::task_repository(db, &task)?,
        };
        let (consumer_confirmed, named) = consumer_evidence(a);
        let commit_key = (product.clone(), commit.to_owned());
        let head_key = (product.clone(), head.to_owned());
        let name_key = named.as_ref().map(|name| (product.clone(), name.clone()));
        let duplicate_of = deliveries
            .get(&commit_key)
            .or_else(|| deliveries.get(&head_key))
            .or_else(|| name_key.as_ref().and_then(|key| names.get(key)))
            .cloned();
        let unique = duplicate_of.is_none();
        let known_product = product != "unknown";
        let qualifies = |unique| {
            known_product
                && rules::verified_change(
                    accepted,
                    linked,
                    reviewed,
                    passed,
                    consumer_confirmed,
                    unique,
                )
        };
        let counted = qualifies(unique);
        let named_change = rules::named_change(counted, named.is_some());
        if qualifies(true) {
            let owner = duplicate_of.as_deref().unwrap_or(id);
            deliveries
                .entry(commit_key)
                .or_insert_with(|| owner.to_owned());
            deliveries
                .entry(head_key)
                .or_insert_with(|| owner.to_owned());
            if let Some(key) = name_key {
                names.entry(key).or_insert_with(|| owner.to_owned());
            }
        }
        let reason = if counted {
            None
        } else if !accepted {
            Some("consumer_not_seated")
        } else if !linked {
            Some("report_not_linked")
        } else if !installed {
            Some("not_installed")
        } else if !reviewed {
            Some("review_unconfirmed")
        } else if !passed {
            Some("gate_not_passed")
        } else if !known_product {
            Some("product_unknown")
        } else if !consumer_confirmed {
            Some("consumer_evidence_missing")
        } else {
            Some("duplicate_change")
        };
        if at >= since {
            results.push(json!({
                "task":id,"product":product,"at":at,"counted":counted,
                "installed":installed,"reviewed":reviewed,"passed":passed,
                "evidence":consumer_confirmed,"named":named_change,
                "reason":reason,"duplicate_of":duplicate_of,
                "rejections":assessments.iter().filter(|a|a["verdict"]=="reject").count()
            }));
        }
    }
    results.reverse();
    Ok(results)
}

#[test]
fn only_first_verified_product_change_counts_across_periods() -> Result<()> {
    let db = Connection::open_in_memory()?;
    db.execute_batch(
        "CREATE TABLE tasks(id,document);
        CREATE TABLE workspace_report_gates(report,status);
        INSERT INTO workspace_report_gates VALUES ('r','pass');
        CREATE TABLE landing_progress(task,report,status,review_commit,review_receipt);",
    )?;
    for (n, kind) in [
        "missing",
        "change",
        "repeat",
        "recheck",
        "cancelled",
        "administrative",
        "samecommit",
        "samehead",
        "another",
    ]
    .iter()
    .enumerate()
    {
        let name = if n >= 6 { *kind } else { "first" };
        let at = format!("1970-01-01T00:00:0{n}Z");
        let phase = if *kind == "cancelled" {
            "cancelled"
        } else {
            "accepted"
        };
        let evidence = if matches!(*kind, "administrative" | "recheck") {
            json!([])
        } else {
            json!([{"reference":format!("ac:product:{name}"),"observation":"confirmed"}])
        };
        let commit = format!("{:040x}", if *kind == "samecommit" { 1 } else { n });
        let head = format!("{:040x}", if *kind == "samehead" { 101 } else { 100 + n });
        let task = json!({"id":kind,"state":{"phase":phase},"repository":"app","latest_report":"r",
            "revisions":[{"consumer":"buyer"}],"reports":[{"id":"r","commit":commit}],
            "assessments":[{"consumer":"buyer","report":"r","recorded_at":at,"verdict":"accept","evidence":evidence}]});
        db.execute("INSERT INTO tasks VALUES(?,?)", [*kind, &task.to_string()])?;
        let report = if *kind == "missing" { "replaced" } else { "r" };
        db.execute(
            "INSERT INTO landing_progress VALUES(?,?,'done',?,?)",
            [
                *kind,
                report,
                &head,
                r#"{"reference":"review","observation":"ok"}"#,
            ],
        )?;
    }
    let mut mains = crate::workspace::lifecycle::Mains::default();
    let first = outcomes(&db, &mains, 0, 1999)?;
    assert_eq!(first.len(), 2);
    assert_eq!(first[0]["counted"], true);
    assert_eq!(first[1]["installed"], false);
    let later = outcomes(&db, &mains, 2000, 9000)?;
    assert_eq!(later.len(), 6);
    assert_eq!(later.iter().filter(|t| t["counted"] == true).count(), 1);
    assert_eq!(later[0]["task"], "another");
    assert_eq!(later[0]["counted"], true);
    // An accept by a successor counts only from the seat of a consumer that held main.
    db.execute(
        "UPDATE tasks SET document=json_set(document,'$.assessments[0].consumer','successor') WHERE id='another'",
        [],
    )?;
    assert_eq!(outcomes(&db, &mains, 2000, 9000)?[0]["counted"], false);
    mains
        .held
        .extend(["buyer".to_owned(), "successor".to_owned()]);
    assert_eq!(outcomes(&db, &mains, 2000, 9000)?[0]["counted"], true);
    Ok(())
}

#[test]
fn unmarked_installed_changes_count_once_with_independent_evidence() -> Result<()> {
    let db = Connection::open_in_memory()?;
    db.execute_batch(
        "CREATE TABLE tasks(id,document);
        CREATE TABLE workspace_report_gates(report,status);
        CREATE TABLE landing_progress(task,report,status,review_commit,review_receipt);",
    )?;
    let rows = [
        ("first", "r-first", 1u64, 101u64, 1, true, None),
        ("second", "r-second", 2, 102, 2, true, Some("second")),
        (
            "duplicate",
            "r-duplicate",
            1,
            103,
            3,
            true,
            Some("duplicate"),
        ),
        ("samehead", "r-samehead", 3, 101, 4, true, None),
        ("crosshead", "r-crosshead", 101, 201, 5, true, None),
        ("investigation", "r-investigation", 4, 104, 6, false, None),
        ("unlinked", "r-replaced", 5, 105, 7, true, Some("unlinked")),
    ];
    for (task, report, commit, head, n, has_evidence, marker) in rows {
        let at = format!("1970-01-01T00:00:0{n}Z");
        let evidence = if has_evidence {
            let reference =
                marker.map_or_else(|| "review".to_owned(), |m| format!("ac:product:{m}"));
            json!([{"reference":reference,"observation":"Confirmed by the consumer."}])
        } else {
            json!([])
        };
        let latest = if task == "unlinked" {
            "r-other"
        } else {
            report
        };
        let commit_id = format!("{commit:040x}");
        let head_id = format!("{head:040x}");
        let document = json!({
            "id":task,"state":{"phase":"accepted"},"repository":"app","latest_report":latest,
            "revisions":[{"consumer":"buyer"}],
            "reports":[{"id":report,"commit":commit_id}],
            "assessments":[
                {"consumer":"buyer","report":report,"recorded_at":"1970-01-01T00:00:00Z","verdict":"reject","evidence":[]},
                {"consumer":"buyer","report":report,"recorded_at":at,"verdict":"accept","evidence":evidence}
            ]
        });
        db.execute(
            "INSERT INTO tasks VALUES(?,?)",
            [task, &document.to_string()],
        )?;
        db.execute(
            "INSERT INTO landing_progress VALUES(?,?,'done',?,?)",
            [
                task,
                report,
                &head_id,
                r#"{"reference":"review","observation":"ok"}"#,
            ],
        )?;
        db.execute(
            "INSERT INTO workspace_report_gates VALUES(?,?)",
            [report, "pass"],
        )?;
    }
    let unknown = json!({
        "id":"unknownprod","state":{"phase":"accepted"},"repository":"unknown","latest_report":"r-unknownprod",
        "revisions":[{"consumer":"buyer"}],
        "reports":[{"id":"r-unknownprod","commit":format!("{:040x}", 6u64)}],
        "assessments":[{"consumer":"buyer","report":"r-unknownprod","recorded_at":"1970-01-01T00:00:08Z","verdict":"accept",
            "evidence":[{"reference":"ac:product:unknown","observation":"Named but no product."}]}]
    });
    db.execute(
        "INSERT INTO tasks VALUES(?,?)",
        ["unknownprod", &unknown.to_string()],
    )?;
    db.execute(
        "INSERT INTO landing_progress VALUES(?,'r-unknownprod','done',?,?)",
        [
            "unknownprod",
            &format!("{:040x}", 106u64),
            r#"{"reference":"review","observation":"ok"}"#,
        ],
    )?;
    db.execute(
        "INSERT INTO workspace_report_gates VALUES('r-unknownprod','pass')",
        [],
    )?;
    let mut mains = crate::workspace::lifecycle::Mains::default();
    let out = outcomes(&db, &mains, 0, 9999)?;
    let by = |id: &str| out.iter().find(|o| o["task"] == id).unwrap();
    assert_eq!(by("first")["counted"], true);
    assert_eq!(by("first")["named"], false);
    assert_eq!(by("first")["evidence"], true);
    assert_eq!(by("first")["reason"], serde_json::Value::Null);
    assert_eq!(by("second")["counted"], true);
    assert_eq!(by("second")["named"], true);
    assert_eq!(by("second")["rejections"], 1);
    assert_eq!(by("duplicate")["counted"], false);
    assert_eq!(by("duplicate")["duplicate_of"], "first");
    assert_eq!(by("duplicate")["reason"], "duplicate_change");
    assert_eq!(by("duplicate")["named"], false);
    assert_eq!(by("samehead")["counted"], false);
    assert_eq!(by("samehead")["duplicate_of"], "first");
    assert_eq!(by("crosshead")["counted"], false);
    assert_eq!(by("crosshead")["duplicate_of"], "first");
    assert_eq!(by("investigation")["counted"], false);
    assert_eq!(by("investigation")["reason"], "consumer_evidence_missing");
    assert_eq!(by("unlinked")["counted"], false);
    assert_eq!(by("unlinked")["reason"], "report_not_linked");
    assert_eq!(by("unknownprod")["counted"], false);
    assert_eq!(by("unknownprod")["named"], false);
    assert_eq!(by("unknownprod")["reason"], "product_unknown");
    assert_eq!(by("unlinked")["named"], false);
    mains.held.insert("buyer".into());
    assert_eq!(outcomes(&db, &mains, 0, 9999)?.len(), 8);
    Ok(())
}

#[cfg(test)]
fn audit_weekly_deliveries(rows: &[(&str, &str, u64, u64)], since: u64) -> Result<Vec<Value>> {
    let db = Connection::open_in_memory()?;
    db.execute_batch(
        "CREATE TABLE tasks(id,document);
      CREATE TABLE workspace_report_gates(report,status);
      CREATE TABLE landing_progress(task,report,status,review_commit,review_receipt);",
    )?;
    for &(task, at, commit, head) in rows {
        let report = format!("r-{task}");
        let document = json!({"id":task,"state":{"phase":"accepted"},"repository":"app","latest_report":report,
          "revisions":[{"consumer":"buyer"}],"reports":[{"id":report,"commit":format!("{commit:040x}")}],
          "assessments":[{"consumer":"buyer","report":report,"recorded_at":at,"verdict":"accept",
          "evidence":[{"reference":"receipt","observation":"confirmed"}]}]});
        db.execute(
            "INSERT INTO tasks VALUES(?,?)",
            [task, &document.to_string()],
        )?;
        db.execute(
            "INSERT INTO landing_progress VALUES(?,?,'done',?,?)",
            [
                task,
                &report,
                &format!("{head:040x}"),
                r#"{"reference":"review","observation":"ok"}"#,
            ],
        )?;
        db.execute(
            "INSERT INTO workspace_report_gates VALUES(?,'pass')",
            [&report],
        )?;
    }
    outcomes(
        &db,
        &crate::workspace::lifecycle::Mains::default(),
        since,
        5000,
    )
}

#[test]
fn audit_weekly_repeated_commit_also_protects_its_reviewed_head() -> Result<()> {
    let rows = audit_weekly_deliveries(
        &[
            ("original", "1970-01-01T00:00:01Z", 1, 11),
            ("recheck", "1970-01-01T00:00:02Z", 1, 12),
            ("retry", "1970-01-01T00:00:03Z", 12, 13),
            ("new", "1970-01-01T00:00:04Z", 20, 21),
        ],
        2000,
    )?;
    assert_eq!(
        rows.iter()
            .filter(|row| row["counted"] == true)
            .map(|row| row["task"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["new"]
    );
    assert_eq!(rows[1]["duplicate_of"], "original");
    Ok(())
}

#[test]
fn audit_weekly_first_acceptance_by_instant_not_timestamp_text() -> Result<()> {
    let rows = audit_weekly_deliveries(
        &[
            ("first", "1970-01-01T00:00:01Z", 1, 11),
            ("second", "1970-01-01T00:00:01.500Z", 1, 12),
        ],
        1500,
    )?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["counted"], false);
    assert_eq!(rows[0]["duplicate_of"], "first");
    Ok(())
}
