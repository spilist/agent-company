//! Acceptance dates come from the journal. A completed landing confirms
//! installation of that report, but does not date it or classify a user benefit.
use super::{Connection, Path, Result, Value, json, rules, storage};
use crate::workspace::{landing::oid, task_time::timestamp};
use std::collections::HashSet;

pub(super) fn read(root: &Path, since: u64, now: u64) -> Result<Vec<Value>> {
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let mains = crate::workspace::lifecycle::Mains::read(&db)?;
    outcomes(&db, &mains, since, now)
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
        "SELECT document FROM tasks WHERE document->>'$.state.phase'='accepted'
        ORDER BY document->>'$.assessments[#-1].recorded_at',id",
    )?;
    let mut rows = stmt.query([])?;
    let mut commits = HashSet::new();
    let mut names = HashSet::new();
    let mut results = Vec::new();
    while let Some(row) = rows.next()? {
        let task: Value = serde_json::from_str(&row.get::<_, String>(0)?)?;
        let assessments = task["assessments"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        let Some(a) = assessments.last().filter(|a| a["verdict"] == "accept") else {
            continue;
        };
        let Some(at) = a["recorded_at"]
            .as_str()
            .and_then(timestamp)
            .and_then(|v| u64::try_from(v.unix_timestamp_nanos() / 1_000_000).ok())
        else {
            continue;
        };
        if at > now {
            continue;
        }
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
        let reviewed = landing.is_some_and(|(head, receipt)| *receipt && oid(head));
        let head = landing.map_or("", |(h, _)| h);
        let passed = crate::workspace::landing::serial::gate_passed(db, report)?;
        let product = match task["repository"].as_str() {
            Some(slug) => slug.to_owned(),
            None => crate::workspace::landing::supervisor::task_repository(db, &task)?,
        };
        let outcome = a["evidence"]
            .as_array()
            .into_iter()
            .flatten()
            .find_map(|e| {
                let name = e["reference"].as_str()?.strip_prefix("ac:product:")?.trim();
                (!name.is_empty() && !e["observation"].as_str()?.trim().is_empty()).then_some(name)
            });
        let key = (product.to_owned(), outcome.unwrap_or_default().to_owned());
        let unique = !names.contains(&key) && !commits.contains(commit) && !commits.contains(head);
        let counted = rules::product_change(
            accepted,
            linked,
            reviewed,
            passed,
            outcome.is_some() && product != "unknown",
            unique,
        );
        if counted {
            names.insert(key);
            commits.insert(commit.to_owned());
            commits.insert(head.to_owned());
        }
        if at >= since {
            results.push(json!({
                "task":id,"product":product,"at":at,"counted":counted,
                "installed":landing.is_some() && linked,"reviewed":reviewed,"passed":passed,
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
