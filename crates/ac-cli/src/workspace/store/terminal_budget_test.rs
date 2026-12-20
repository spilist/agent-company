use super::*;
use serde_json::json;
use std::time::Duration;

const SESSION: &str = "budget-session";
const MIB: u64 = 1024 * 1024;

fn row(n: usize, pad: usize) -> String {
    let text = format!("Word {n} {}", "x".repeat(pad));
    format!(
        "{}\n",
        json!({
            "parentUuid": "00000000-0000-4000-8000-0000000000aa", "isSidechain": false,
            "promptId": "00000000-0000-4000-8000-0000000000bb", "type": "user",
            "message": {"role": "user", "content": text}, "origin": {"kind": "human"},
            "turnOrigin": "human", "uuid": format!("u-{n}"),
            "timestamp": format!("2026-12-08T00:00:{:02}.000Z", n % 60),
            "userType": "external", "entrypoint": "cli", "cwd": "/work/project",
            "sessionId": SESSION, "version": "2.1.337", "gitBranch": "main"
        })
    )
}

#[test]
fn a_near_budget_log_that_imports_inline_reads_no_more_than_the_budget() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("store");
    std::fs::create_dir_all(&root).unwrap();
    let log = dir.path().join("log.jsonl");
    let rows = |from: usize, to: usize| (from..to).map(|n| row(n, 20_000)).collect::<String>();
    std::fs::write(&log, rows(0, 12)).unwrap();
    crate::conversations::import("claude", &root, std::slice::from_ref(&log)).unwrap();
    let archived = std::fs::metadata(&log).unwrap().len();
    let mut text = std::fs::read_to_string(&log).unwrap();
    text.push_str(&rows(12, 21));
    std::fs::write(&log, text).unwrap();
    let length = std::fs::metadata(&log).unwrap().len();
    assert!(
        archived > MIB / 5 && length < MIB / 2 && length > MIB * 2 / 5,
        "{archived} {length}"
    );

    rusqlite::Connection::open(root.join("journal.sqlite3"))
        .unwrap()
        .execute_batch("CREATE TABLE workspace_deliveries(id TEXT PRIMARY KEY, document TEXT);")
        .unwrap();
    let hook = dir.path().join("inputs.sqlite3");
    let db = rusqlite::Connection::open(&hook).unwrap();
    db.execute_batch("CREATE TABLE input_event(id INTEGER PRIMARY KEY,session TEXT,turn TEXT,text TEXT,provider TEXT,checkout TEXT,source TEXT,at INTEGER);").unwrap();
    db.execute(
        "INSERT INTO input_event(session,turn,text,provider,source,at) VALUES (?1,'t','typed','claude',?2,1796688010)",
        rusqlite::params![SESSION, log.to_str().unwrap()],
    )
    .unwrap();
    drop(db);

    let mut budget = Budget::with(MIB, Duration::from_secs(30));
    let (found, reach) = load_from(&root, &hook, SESSION, &mut budget);
    assert!(found.is_some());
    assert_eq!(reach.log, Log::Matches, "{reach:?}");
    assert_eq!(reach.captured_later, Some(0), "{reach:?}");
    assert!(
        budget.read() > length,
        "the pass reads more than one copy of the log: {}",
        budget.read()
    );
    assert!(
        budget.read() <= MIB,
        "read {} bytes against a {MIB} byte budget",
        budget.read()
    );
    // prefix hash + tail + inline import; the old second hash would add
    // another `length` and pass the bound.
    assert!(budget.read() >= archived + (length - archived) + length);
}
