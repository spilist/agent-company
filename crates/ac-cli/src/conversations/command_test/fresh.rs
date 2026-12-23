use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

const SESSION: &str = "00000000-0000-4000-8000-000000000001";
const HOOK: &str = "agent-company/codex-inputs.sqlite3";

pub fn typed(uuid: &str, second: u8, text: &str) -> Value {
    json!({"type": "user", "uuid": uuid, "sessionId": SESSION, "isSidechain": false,
        "timestamp": format!("2026-12-08T00:00:{second:02}.000Z"), "promptSource": "typed",
        "message": {"role": "user", "content": text}, "origin": {"kind": "human"}})
}

struct Fixture {
    directory: tempfile::TempDir,
    log: PathBuf,
}

impl Fixture {
    fn new(rows: &[Value]) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let log = directory.path().join("main.jsonl");
        fs::create_dir(directory.path().join("agent-company")).unwrap();
        fs::create_dir(directory.path().join("store")).unwrap();
        let journal = rusqlite::Connection::open(directory.path().join("store/journal.sqlite3"));
        let table =
            "CREATE TABLE workspace_deliveries (id TEXT PRIMARY KEY, document TEXT NOT NULL);";
        journal.unwrap().execute_batch(table).unwrap();
        let fixture = Self { directory, log };
        fixture.write(rows);
        fixture
    }

    fn write(&self, rows: &[Value]) {
        let text: String = rows.iter().map(|row| format!("{row}\n")).collect();
        fs::write(&self.log, text).unwrap();
    }

    fn hook(&self) -> rusqlite::Connection {
        let db = rusqlite::Connection::open(self.directory.path().join(HOOK)).unwrap();
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL,
               turn TEXT NOT NULL, text TEXT NOT NULL, provider TEXT NOT NULL DEFAULT 'codex',
               checkout TEXT, source TEXT, at INTEGER, goal TEXT, repeat_of INTEGER);
             CREATE TABLE IF NOT EXISTS input_gap (provider TEXT, session TEXT, checkout TEXT,
               goal TEXT, at INTEGER, PRIMARY KEY(provider, session, checkout, goal));",
        )
        .unwrap();
        db
    }

    fn receive(&self, provider: &str, source: Option<&Path>, second: i64, text: &str) {
        let row = "INSERT INTO input_event(session,turn,text,provider,source,at) VALUES (?1,'t',?2,?3,?4,?5)";
        let source = source.and_then(Path::to_str);
        let at = 1_796_688_000 + second;
        self.hook()
            .execute(row, rusqlite::params![SESSION, text, provider, source, at])
            .unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
        command
            .args(["conversations", args[0]])
            .args((args[0] == "import").then_some("claude"))
            .arg(self.directory.path().join("store"))
            .args(&args[1..])
            .env("HOME", self.directory.path())
            .env("XDG_STATE_HOME", self.directory.path())
            .env_remove("AC_CONTEXT_GOAL");
        command
    }

    fn status(&self) -> (Value, String) {
        let output = self.command(&["statements", SESSION, "--status"]).output();
        shown(output.unwrap())
    }
}

fn shown(output: Output) -> (Value, String) {
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{stderr}");
    (serde_json::from_slice(&output.stdout).unwrap(), stderr)
}

fn events(value: &Value) -> Vec<&str> {
    let rows = value["statements"].as_array().unwrap().iter();
    rows.map(|row| row["event"].as_str().unwrap()).collect()
}

#[test]
fn statements_catch_up_every_recorded_source_and_report_what_the_agent_never_received() {
    let queue = |operation: &str| {
        json!({"type": "queue-operation", "operation": operation, "content": "draft",
            "timestamp": "2026-12-08T00:00:06.000Z", "sessionId": SESSION})
    };
    let long = "둘째 말, in the same turn. ".repeat(60) + "End.";
    let fixture = Fixture::new(&[typed("a-1", 5, "First.")]);
    fixture.receive("claude", Some(&fixture.log), 5, "First.");
    let (first, stderr) = fixture.status();
    assert_eq!((events(&first), &stderr[..]), (vec!["a-1"], ""));
    let drafted = [queue("enqueue"), queue("popAll")];
    let mut rows = [
        vec![typed("a-2", 5, &long)],
        drafted.to_vec(),
        drafted.to_vec(),
    ]
    .concat();
    fixture.write(&rows);
    fixture.receive("claude", Some(&fixture.log), 5, &long);
    for _ in 0..2 {
        fixture.receive("claude", Some(&fixture.log), 6, "draft");
    }
    let other = fixture.directory.path().join("codex.jsonl");
    let codex = |id: &str, origin: &str, text: &str| {
        json!({"type": "response_item", "timestamp": "2026-12-08T00:00:07.000Z",
            "payload": {"type": "message", "role": "user", "id": id,
                "content": [{"type": "input_text", "text": text}],
                "internal_chat_message_metadata_passthrough": {
                    "content_item_metadata": [{"provenance": {"type": origin}}]}}})
    };
    let context = codex("c-0", "harness", "Context the program added.");
    let said = codex("c-1", "user", "To Codex.");
    let compacted = json!({"type": "compacted", "payload": {"message": "Shortened."}});
    let meta = json!({"type": "session_meta", "payload": {"id": SESSION}});
    fs::write(&other, format!("{meta}\n{compacted}\n{context}\n{said}\n")).unwrap();
    fixture.receive("codex", Some(&other), 7, "To Codex.");
    let elsewhere = "INSERT INTO input_event(session,turn,text,provider,source,at)
        SELECT 'other',turn,'Elsewhere.',provider,source,at FROM input_event WHERE id=1";
    fixture.hook().execute(elsewhere, []).unwrap();
    let (shown, stderr) = fixture.status();
    assert_eq!(events(&shown), ["a-1", "a-2", "c-1"], "{shown}");
    assert_eq!(shown["statements"][1]["text"], long);
    let source = |agent: &str, log: &Path, import: &str| json!({"agent": agent, "log": log, "import": import, "error": null});
    assert_eq!(
        shown["freshness"],
        json!({"read_through": "2026-12-08T00:00:07.000Z", "captured_later": 0,
            "captures": {"person": 3, "sent_by_ac": 0, "automated": 0, "unmatched_ids": [],
                "unarchived": [{"id": 3, "evidence": "withdrawn"}, {"id": 4, "evidence": "withdrawn"}]},
            "sources": [source("claude", &fixture.log, "imported"), source("codex", &other, "imported")],
            "deliveries_read": true, "unread": []})
    );
    assert_eq!(
        stderr,
        format!(
            "Session {SESSION}: captured prompt(s) [3, 4] were withdrawn before delivery; the agent never received them.\n"
        )
    );
    rows.extend((0..407).map(|i| {
        let mut row = typed(&format!("m-{i}"), 0, &format!("More {i}."));
        row["timestamp"] = json!(format!(
            "2026-12-08T00:{:02}:{:02}.000Z",
            1 + i / 60,
            i % 60
        ));
        row
    }));
    let notice = "Agent Company delivery delivery-1. Read it.";
    let mut printed = typed("printed", 9, "Printed.");
    printed["origin"] = json!({"kind": "service"});
    let mut noted = typed("noted", 10, "note");
    noted["origin"] = json!({"kind": "task-notification"});
    noted["promptSource"] = json!("system");
    let others = [typed("told", 8, notice), printed, noted];
    fixture.write(&[&rows[..], &others[..]].concat());
    let journal = fixture.directory.path().join("store/journal.sqlite3");
    let sent = "INSERT INTO workspace_deliveries VALUES ('delivery-1', json_object('provider_session', ?1))";
    let journal = rusqlite::Connection::open(journal).unwrap();
    journal.execute(sent, [SESSION]).unwrap();
    for (second, text) in [(8, notice), (9, "Printed."), (10, "note")] {
        fixture.receive("claude", Some(&fixture.log), second, text);
    }
    let more = "INSERT INTO input_event(session,turn,text,provider,source,at)
        WITH RECURSIVE n(i) AS (VALUES (0) UNION ALL SELECT i+1 FROM n WHERE i<406)
        SELECT session,turn,'More ' || i || '.',provider,source,at+55+i-20*(i BETWEEN 340 AND 385)
        FROM input_event, n WHERE id=1 ORDER BY i";
    fixture.hook().execute(more, []).unwrap();
    let (grown, _) = fixture.status();
    let listed = events(&grown);
    assert_eq!(listed[..3], ["a-1", "a-2", "c-1"]);
    assert!(
        listed[3..]
            .iter()
            .copied()
            .eq(rows[5..].iter().map(|row| row["uuid"].as_str().unwrap()))
    );
    let freshness = &grown["freshness"];
    assert_eq!(freshness["captured_later"], 0, "{freshness}");
    assert_eq!(
        freshness["captures"],
        json!({"person": 410, "sent_by_ac": 1, "automated": 1, "unmatched_ids": [],
            "unarchived": [{"id": 3, "evidence": "withdrawn"}, {"id": 4, "evidence": "withdrawn"},
                {"id": 9, "evidence": "automated:task-notification"}]})
    );
    assert_eq!(
        freshness["sources"],
        json!([
            source("claude", &fixture.log, "imported"),
            source("codex", &other, "current")
        ])
    );
}

#[test]
fn an_unknown_in_coverage_is_said_without_prompt_text_and_keeps_archived_statements() {
    let archived = typed("a-1", 1, "Archived words.");
    let one = |fixture: &Fixture| {
        fixture.receive("claude", Some(&fixture.log), 1, "Archived words.");
    };
    type Case<'a> = (&'a str, &'a dyn Fn(&Fixture));
    let cases: [Case; 11] = [
        ("capture store is absent", &|_| ()),
        ("no prompt capture is recorded", &|f| drop(f.hook())),
        ("predates source capture", &|f| {
            let table = "ALTER TABLE input_event DROP COLUMN source";
            f.hook().execute_batch(table).unwrap();
        }),
        ("no missing-prompt gap records", &|f| {
            one(f);
            f.hook().execute_batch("DROP TABLE input_gap").unwrap();
        }),
        ("no recorded source log", &|f| {
            one(f);
            f.receive("claude", None, 5, "Private words.");
        }),
        ("missing-prompt gap(s) are recorded", &|f| {
            one(f);
            let gap = "INSERT INTO input_gap VALUES ('claude',?1,'/work','',10)";
            f.hook().execute(gap, [SESSION]).unwrap();
        }),
        ("recorded source is unavailable", &|f| {
            one(f);
            let absent = f.directory.path().join("absent.jsonl");
            f.receive("claude", Some(&absent), 5, "Private words.");
        }),
        ("501 captured prompt(s) could not be matched", &|f| {
            one(f);
            let many = "INSERT INTO input_event(session,turn,text,provider,source,at)
                WITH RECURSIVE n(i) AS (VALUES (1) UNION ALL SELECT i+1 FROM n WHERE i<500)
                SELECT session,turn,'Private words. ' || i,provider,source,at+20 FROM input_event, n WHERE id=1";
            f.hook().execute(many, []).unwrap();
            f.receive("claude", Some(&f.log), 10, "Private words.");
        }),
        ("2 captured prompt(s) could not be matched", &|f| {
            one(f);
            one(f);
        }),
        ("conflicts with the preserved record", &|f| {
            one(f);
            f.write(&[typed("a-1", 1, "Private words.")]);
        }),
        ("delivery table was not read", &|f| {
            one(f);
            fs::remove_file(f.directory.path().join("store/journal.sqlite3")).unwrap();
        }),
    ];
    for (reason, change) in cases {
        let fixture = Fixture::new(std::slice::from_ref(&archived));
        let log = fixture.log.to_str().unwrap();
        shown(fixture.command(&["import", log]).output().unwrap());
        change(&fixture);
        let (shown, stderr) = fixture.status();
        assert_eq!(events(&shown), ["a-1"], "{reason}");
        assert_eq!(shown["statements"][0]["text"], "Archived words.");
        let freshness = &shown["freshness"];
        assert!(freshness["captured_later"].is_null(), "{reason}");
        assert!(freshness["unread"].to_string().contains(reason), "{shown}");
        if reason == "recorded source is unavailable" {
            assert_eq!(freshness["captures"]["person"], 1);
            assert_eq!(freshness["sources"][1]["import"], "failed");
        }
        if reason.starts_with("501 ") {
            let ids = json!((2..=502).collect::<Vec<i64>>());
            assert_eq!(freshness["captures"]["unmatched_ids"], ids);
        }
        assert!(stderr.contains("Coverage unknown") && stderr.contains(reason));
        let plain = fixture.command(&["statements", SESSION]).output().unwrap();
        assert!(plain.status.success());
        assert!(String::from_utf8_lossy(&plain.stderr).contains("Coverage unknown"));
        for said in [freshness.to_string(), stderr] {
            assert!(!said.contains("Archived words.") && !said.contains("Private words."));
        }
    }
}

#[test]
fn two_concurrent_reads_import_one_extension_without_conflict_or_false_zero() {
    let rows = [typed("a-1", 1, "First."), typed("a-2", 2, "Second.")];
    let fixture = Fixture::new(&rows[..1]);
    let log = fixture.log.to_str().unwrap();
    shown(fixture.command(&["import", log]).output().unwrap());
    fixture.write(&rows);
    fixture.receive("claude", Some(&fixture.log), 1, "First.");
    fixture.receive("claude", Some(&fixture.log), 2, "Second.");
    let readers = [(); 2].map(|()| {
        let mut command = fixture.command(&["statements", SESSION, "--status"]);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        command.spawn().unwrap()
    });
    for reader in readers {
        let (shown, _) = shown(reader.wait_with_output().unwrap());
        assert_eq!(events(&shown), ["a-1", "a-2"], "{shown}");
        let freshness = &shown["freshness"];
        assert_eq!(
            freshness["captured_later"].is_null(),
            freshness["unread"] != json!([])
        );
    }
}
