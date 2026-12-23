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
            rules::verified_change(
                known_product,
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
fn an_accepted_change_counts_once_by_commit_head_or_name_and_says_why_not_otherwise() -> Result<()>
{
    let db = Connection::open_in_memory()?;
    db.execute_batch(
        "CREATE TABLE tasks(id,document);
        CREATE TABLE workspace_report_gates(report,status);
        CREATE TABLE landing_progress(task,report,status,review_commit,review_receipt);",
    )?;
    let change = "ac:product:first";
    let (duplicate, first) = (Some("duplicate_change"), Some("change"));
    let rows = [
        // task, second, commit, reviewed head, evidence, reason not to count, first delivery
        ("missing", "01", 1, 101, change, Some("not_installed"), None),
        ("change", "02", 2, 102, change, None, None),
        // Later than the change, though its text sorts before it.
        ("name", "02.500", 3, 103, change, duplicate, first),
        ("commit", "03", 2, 104, "review", duplicate, first),
        ("retried", "04", 104, 105, "review", duplicate, first),
        ("head", "05", 6, 102, "review", duplicate, first),
        ("plain", "06", 7, 107, "review", None, None),
        (
            "unproven",
            "07",
            8,
            108,
            "",
            Some("consumer_evidence_missing"),
            None,
        ),
        (
            "unlinked",
            "08",
            9,
            109,
            "ac:product:unlinked",
            Some("report_not_linked"),
            None,
        ),
        (
            "nowhere",
            "09",
            10,
            110,
            "review",
            Some("product_unknown"),
            None,
        ),
        (
            "unreviewed",
            "10",
            11,
            111,
            "review",
            Some("review_unconfirmed"),
            None,
        ),
        (
            "ungated",
            "11",
            12,
            112,
            "review",
            Some("gate_not_passed"),
            None,
        ),
        (
            "successor",
            "12",
            13,
            113,
            "review",
            Some("consumer_not_seated"),
            None,
        ),
        ("later", "14", 14, 114, "review", None, None),
        ("cancelled", "12", 15, 115, "review", None, None),
    ];
    for (task, second, commit, head, reference, ..) in rows {
        let document = json!({
            "id":task, "repository":if task == "nowhere" { "unknown" } else { "app" },
            "state":{"phase":if task == "cancelled" { task } else { "accepted" }},
            "latest_report":if task == "unlinked" { "another" } else { task },
            "revisions":[{"consumer":"buyer"}],
            "reports":[{"id":task,"commit":format!("{commit:040x}")}],
            "assessments":[
                {"consumer":"buyer","report":task,"recorded_at":"1970-01-01T00:00:00Z","verdict":"reject","evidence":[]},
                {"consumer":if task == "successor" { task } else { "buyer" },"report":task,"verdict":"accept",
                 "recorded_at":format!("1970-01-01T00:00:{second}Z"),"evidence":[{"reference":reference,"observation":"confirmed"}]}
            ]
        });
        let landed = if task == "missing" { "replaced" } else { task };
        let receipt = if task == "unreviewed" {
            "{}"
        } else {
            r#"{"reference":"review","observation":"ok"}"#
        };
        let gate = if task == "ungated" { "fail" } else { "pass" };
        db.execute(
            "INSERT INTO tasks VALUES(?,?)",
            [task, &document.to_string()],
        )?;
        db.execute(
            "INSERT INTO landing_progress VALUES(?,?,'done',?,?)",
            [task, landed, &format!("{head:040x}"), receipt],
        )?;
        db.execute(
            "INSERT INTO workspace_report_gates VALUES(?,?)",
            [task, gate],
        )?;
    }
    let mut mains = crate::workspace::lifecycle::Mains::default();
    let mut all = outcomes(&db, &mains, 0, 13_000)?;
    // A period still knows the first delivery that came before it.
    assert_eq!(outcomes(&db, &mains, 2_500, 13_000)?, all[..all.len() - 2]);
    all.reverse();
    assert_eq!(all.len(), rows.len() - 2);
    for (outcome, (task, .., reason, original)) in all.iter().zip(rows) {
        assert_eq!(outcome["task"], task);
        assert_eq!(outcome["reason"], json!(reason), "{task}");
        assert_eq!(outcome["counted"], reason.is_none(), "{task}");
        assert_eq!(outcome["duplicate_of"], json!(original), "{task}");
        assert_eq!(outcome["named"], task == "change", "{task}");
        assert_eq!(outcome["evidence"], task != "unproven", "{task}");
        let installed = !["missing", "unlinked"].contains(&task);
        assert_eq!(outcome["installed"], installed, "{task}");
        let reviewed = !["missing", "unreviewed"].contains(&task);
        assert_eq!(outcome["reviewed"], reviewed, "{task}");
        assert_eq!(outcome["passed"], task != "ungated", "{task}");
        assert_eq!(outcome["rejections"], 1, "{task}");
    }
    // A successor's acceptance counts only from the seat of a consumer that held main.
    let held = ["buyer".to_owned(), "successor".to_owned()];
    mains.held.extend(held);
    assert_eq!(outcomes(&db, &mains, 12_000, 13_000)?[0]["counted"], true);
    Ok(())
}
