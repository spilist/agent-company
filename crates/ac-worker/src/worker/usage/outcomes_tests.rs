use super::*;

#[test]
fn an_accepted_change_counts_once_by_commit_head_or_name_and_says_why_not_otherwise() -> Result<()>
{
    let db = Connection::open_in_memory()?;
    db.execute_batch(
        "CREATE TABLE tasks(id,document);
        CREATE TABLE workspace_report_gates(report,status);",
    )?;
    let change = "ac:product:first";
    let (duplicate, first) = (Some("duplicate_change"), Some("change"));
    let rows = [
        ("missing", "01", 1, 101, change, Some("not_installed"), None),
        ("change", "02", 2, 102, change, None, None),
        ("name", "02.500", 3, 103, change, duplicate, first),
        ("commit", "03", 2, 104, "review", duplicate, first),
        ("retried", "04", 104, 105, "review", duplicate, first),
        ("head", "05", 6, 102, "review", duplicate, first),
        ("plain", "06", 7, 107, "review", None, None),
        (
            "repeat",
            "06.500",
            7,
            116,
            "review",
            duplicate,
            Some("plain"),
        ),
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
            "ac:product:unknown",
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
    let mut installs = Installed::new();
    for (task, second, commit, head, reference, ..) in rows {
        let report = format!("r-{task}");
        let document = json!({
            "id":task, "repository":if task == "nowhere" { "unknown" } else { "app" },
            "state":{"phase":if task == "cancelled" { task } else { "accepted" }},
            "latest_report":if task == "unlinked" { "another" } else { &report },
            "revisions":[{"consumer":"buyer"}],
            "reports":[{"id":report,"commit":format!("{commit:040x}")}],
            "assessments":[
                {"consumer":"buyer","report":report,"recorded_at":"1970-01-01T00:00:00Z","verdict":"reject","evidence":[]},
                {"consumer":if task == "successor" { task } else { "buyer" },"report":report,"verdict":"accept",
                 "recorded_at":format!("1970-01-01T00:00:{second}Z"),"evidence":[{"reference":reference,"observation":"confirmed"}]}
            ]
        });
        if task != "missing" {
            let landed = (format!("{head:040x}"), task != "unreviewed");
            installs.insert((task.to_owned(), report.clone()), landed);
        }
        let gate = if task == "ungated" { "fail" } else { "pass" };
        db.execute(
            "INSERT INTO tasks VALUES(?,?)",
            [task, &document.to_string()],
        )?;
        db.execute(
            "INSERT INTO workspace_report_gates VALUES(?,?)",
            [&report, gate],
        )?;
    }
    let mut mains = crate::lifecycle::Mains::default();
    let mut all = outcomes(&db, &mains, &installs, 0, 13_000)?;
    assert_eq!(
        outcomes(&db, &mains, &installs, 2_500, 13_000)?,
        all[..all.len() - 2]
    );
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
    let held = ["buyer".to_owned(), "successor".to_owned()];
    mains.held.extend(held);
    assert_eq!(
        outcomes(&db, &mains, &installs, 12_000, 13_000)?[0]["counted"],
        true
    );
    Ok(())
}

#[test]
fn outcomes_query_count_is_bounded_and_empty_window_skips_full_documents() -> Result<()> {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    let measure = |total: usize,
                   cancelled: usize,
                   since: u64,
                   add_unparseable_history: bool|
     -> Result<(Vec<Value>, usize, usize)> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(
            "CREATE TABLE tasks(id TEXT PRIMARY KEY, document TEXT);
             CREATE TABLE workspace_report_gates(report TEXT, status TEXT);
             CREATE TABLE missions(id TEXT PRIMARY KEY, document TEXT);
             INSERT INTO missions VALUES('m1', '{\"id\":\"m1\",\"repository\":\"app\"}');
             INSERT INTO missions VALUES('m2', '{\"id\":\"m2\"}');",
        )?;
        let mut installs = Installed::new();
        for i in 0..total {
            let id = format!("t-{i:04}");
            let report = format!("r-{i:04}");
            let tail = total - i;
            let sec = if tail > 3 { i + 1 } else { 10_000 + (3 - tail) };
            let dt = time::OffsetDateTime::from_unix_timestamp(sec as i64)
                .unwrap()
                .format(&time::format_description::well_known::Rfc3339)
                .unwrap();
            let mut doc = json!({
                "id": id,
                "mission": if tail == 1 { "m2" } else { "m1" },
                "state": {"phase": "accepted"},
                "latest_report": report,
                "revisions": [{"consumer": "buyer"}],
                "reports": [{"id": report, "commit": format!("{:040x}", i + 1)}],
                "assessments": [{
                    "consumer": "buyer",
                    "report": report,
                    "verdict": "accept",
                    "recorded_at": dt,
                    "evidence": [{"reference": "review", "observation": "ok"}]
                }]
            });
            if tail == 3 {
                doc["repository"] = json!("direct");
            }
            db.execute("INSERT INTO tasks VALUES(?, ?)", [&id, &doc.to_string()])?;
            db.execute(
                "INSERT INTO workspace_report_gates VALUES(?, 'pass')",
                [&report],
            )?;
            installs.insert((id, report), (format!("{:040x}", i + 100_000), true));
        }
        if add_unparseable_history {
            let broken = json!({
                "state": {"phase": "accepted"},
                "assessments": [{"verdict": "accept", "recorded_at": "1970-01-01T00:00:01Z"}]
            });
            db.execute(
                "INSERT INTO tasks VALUES('broken-history', ?)",
                [broken.to_string()],
            )?;
        }
        for i in 0..cancelled {
            let id = format!("c-{i:04}");
            let doc = json!({"id": id, "mission": "m1", "state": {"phase": "cancelled"}});
            db.execute("INSERT INTO tasks VALUES(?, ?)", [&id, &doc.to_string()])?;
        }

        let queries = Arc::new(AtomicUsize::new(0));
        let id_reads = Arc::new(AtomicUsize::new(0));
        let q_counter = queries.clone();
        let id_counter = id_reads.clone();
        db.create_scalar_function(
            "count_query",
            0,
            rusqlite::functions::FunctionFlags::empty(),
            move |_| {
                q_counter.fetch_add(1, Ordering::Relaxed);
                Ok(1i64)
            },
        )?;
        db.create_scalar_function(
            "count_id",
            1,
            rusqlite::functions::FunctionFlags::empty(),
            move |ctx| {
                id_counter.fetch_add(1, Ordering::Relaxed);
                ctx.get::<String>(0)
            },
        )?;
        db.execute_batch(
            "CREATE TEMP VIEW tasks AS WITH tick AS MATERIALIZED (SELECT count_query()) SELECT count_id(t.id) AS id, t.document FROM main.tasks t JOIN tick;
             CREATE TEMP VIEW workspace_report_gates AS WITH tick AS MATERIALIZED (SELECT count_query()) SELECT g.report, g.status FROM main.workspace_report_gates g JOIN tick;
             CREATE TEMP VIEW missions AS WITH tick AS MATERIALIZED (SELECT count_query()) SELECT m.id, m.document FROM main.missions m JOIN tick;",
        )?;

        let mains = crate::lifecycle::Mains::default();
        let rows = outcomes(&db, &mains, &installs, since, 20_000_000)?;
        Ok((
            rows,
            queries.load(Ordering::Relaxed),
            id_reads.load(Ordering::Relaxed),
        ))
    };

    let (small_rows, small_queries, small_id_reads) = measure(10, 0, 9_000_000, false)?;
    let (large_rows, large_queries, large_id_reads) = measure(200, 200, 9_000_000, false)?;
    let (empty_rows, empty_queries, empty_id_reads) = measure(200, 200, 15_000_000, true)?;

    let expected = |base: usize| {
        vec![
            json!({"task":format!("t-{:04}", base + 2),"product":"ac","at":10_002_000,"counted":true,"installed":true,"reviewed":true,"passed":true,"evidence":true,"named":false,"reason":null,"duplicate_of":null,"rejections":0}),
            json!({"task":format!("t-{:04}", base + 1),"product":"app","at":10_001_000,"counted":true,"installed":true,"reviewed":true,"passed":true,"evidence":true,"named":false,"reason":null,"duplicate_of":null,"rejections":0}),
            json!({"task":format!("t-{:04}", base),"product":"direct","at":10_000_000,"counted":true,"installed":true,"reviewed":true,"passed":true,"evidence":true,"named":false,"reason":null,"duplicate_of":null,"rejections":0}),
        ]
    };
    assert_eq!(small_rows, expected(7));
    assert_eq!(large_rows, expected(197));
    assert!(empty_rows.is_empty());
    assert_eq!(small_queries, 4);
    assert_eq!(large_queries, 4);
    assert_eq!(empty_queries, 1);
    assert!(small_id_reads > 0);
    assert!(large_id_reads > 0);
    assert_eq!(empty_id_reads, 0);
    Ok(())
}

#[test]
fn streaming_outcomes_preserves_timezone_order_tie_breaks_and_cross_window_dedup() -> Result<()> {
    let db = Connection::open_in_memory()?;
    db.execute_batch(
        "CREATE TABLE tasks(id TEXT PRIMARY KEY, document TEXT);
         CREATE TABLE workspace_report_gates(report TEXT, status TEXT);
         CREATE TABLE missions(id TEXT PRIMARY KEY, document TEXT);
         INSERT INTO missions VALUES('m1', '{\"id\":\"m1\",\"repository\":\"app\"}');
         INSERT INTO missions VALUES('m2', '{\"id\":\"m2\"}');",
    )?;
    let mut installs = Installed::new();
    let specs = [
        (
            "z-late",
            "1970-01-01T00:00:20Z",
            "m1",
            None,
            1,
            201,
            "ac:product:feat",
        ),
        (
            "tie-b",
            "1970-01-01T09:00:10+09:00",
            "m2",
            None,
            2,
            202,
            "review",
        ),
        (
            "tie-a",
            "1969-12-31T19:00:10-05:00",
            "m2",
            None,
            2,
            203,
            "review",
        ),
        (
            "a-early",
            "1970-01-01T09:00:05+09:00",
            "m1",
            Some("app"),
            1,
            204,
            "ac:product:feat",
        ),
        (
            "future",
            "1970-01-01T00:01:00Z",
            "m1",
            None,
            9,
            209,
            "review",
        ),
    ];
    for (id, recorded_at, mission, repo, commit, head, reference) in specs {
        let report = format!("r-{id}");
        let mut doc = json!({
            "id": id,
            "mission": mission,
            "state": {"phase": "accepted"},
            "latest_report": report,
            "revisions": [{"consumer": "buyer"}],
            "reports": [{"id": report, "commit": format!("{commit:040x}")}],
            "assessments": [{
                "consumer": "buyer",
                "report": report,
                "verdict": "accept",
                "recorded_at": recorded_at,
                "evidence": [{"reference": reference, "observation": "ok"}]
            }]
        });
        if let Some(slug) = repo {
            doc["repository"] = json!(slug);
        }
        db.execute("INSERT INTO tasks VALUES(?, ?)", [id, &doc.to_string()])?;
        db.execute(
            "INSERT INTO workspace_report_gates VALUES(?, 'pass')",
            [&report],
        )?;
        installs.insert((id.to_owned(), report), (format!("{head:040x}"), true));
    }

    let mains = crate::lifecycle::Mains::default();
    let window = outcomes(&db, &mains, &installs, 10_000, 30_000)?;
    assert_eq!(window.len(), 3);
    assert_eq!(window[0]["task"], "z-late");
    assert_eq!(window[0]["product"], "app");
    assert_eq!(window[0]["counted"], false);
    assert_eq!(window[0]["reason"], "duplicate_change");
    assert_eq!(window[0]["duplicate_of"], "a-early");

    assert_eq!(window[1]["task"], "tie-b");
    assert_eq!(window[1]["product"], "ac");
    assert_eq!(window[1]["counted"], false);
    assert_eq!(window[1]["reason"], "duplicate_change");
    assert_eq!(window[1]["duplicate_of"], "tie-a");

    assert_eq!(window[2]["task"], "tie-a");
    assert_eq!(window[2]["product"], "ac");
    assert_eq!(window[2]["counted"], true);
    assert_eq!(window[2]["duplicate_of"], json!(null));
    Ok(())
}
