use super::*;
use crate::{conversations, journal, storage, threads::main_history};
use serde_json::json;

struct Fixture {
    root: tempfile::TempDir,
    db: Connection,
}

#[rustfmt::skip]
impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let mut db = storage::database(&root.path().join("journal.sqlite3")).unwrap();
        journal::store::begin(&mut db).unwrap().commit().unwrap();
        db.execute_batch("CREATE TABLE workspace_answer_reads(actor TEXT,comment TEXT,version INTEGER,PRIMARY KEY(actor,comment));").unwrap();
        db.execute("INSERT INTO workspace_sessions(id,document) VALUES ('main',?1)", [json!({"provider_session":"provider"}).to_string()]).unwrap();
        db.execute("INSERT INTO workspace_threads(id,target_key,target,revision,generation,session,route_role) VALUES ('thread','thread','{}',1,1,'main','main')", []).unwrap();
        Self { root, db }
    }
    fn comment(&self, id: &str, actor: &str, at: &str, answers: &[(&str, i64)]) {
        let source = json!({"record":{"actor":actor,"answers":answers}}).to_string();
        let digest = storage::digest(source.as_bytes());
        self.db.execute("INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) VALUES (?1,'thread',?2,?1,?3,?4,?5)", params![id, actor, at, source, digest]).unwrap();
    }
    fn amendment(&self, id: &str, comment: &str) {
        self.db.execute("INSERT INTO workspace_amendments(id,comment,body,recorded_at,source,digest) VALUES (?1,?2,'later','2026-12-08T00:00:00.700Z','{}','d')", params![id, comment]).unwrap();
    }
    fn terminal_answer(&self, id: &str, source: &str, reference: &str, amendment: i64) {
        self.db.execute("INSERT INTO workspace_message_outcomes(id,thread,source,kind,reference,reason) VALUES (?1,'thread',?2,'answered',?3,NULL)", params![id, source, reference]).unwrap();
        let request = json!({"key":id,"actor":"main","command":{"operation":"message_outcome"}}).to_string();
        let receipt = json!({"key":id,"boundary":"terminal","recorded_at":"2026-12-08T00:00:03.000Z","result":{"amendment":amendment}}).to_string();
        self.db.execute("INSERT INTO workspace_requests(key,request,receipt) VALUES (?1,?2,?3)", params![id, request, receipt]).unwrap();
    }
    fn log(&self, question: &str, answer_at: &str) {
        let rows = [
            json!({"isSidechain":false,"promptId":"p","type":"user","message":{"role":"user","content":"Question"},"origin":{"kind":"human"},"turnOrigin":"human","uuid":question,"timestamp":"2026-12-08T00:00:01.000Z","userType":"external","entrypoint":"cli","cwd":"/work/project","sessionId":"provider","version":"2.1.337","gitBranch":"main"}),
            json!({"parentUuid":"p","isSidechain":false,"type":"assistant","message":{"role":"assistant","stop_reason":"end_turn","content":[{"type":"text","text":"Answer"}]},"uuid":"answer","timestamp":answer_at,"sessionId":"provider"}),
        ];
        let path = self.root.path().join("log.jsonl");
        std::fs::write(&path, rows.iter().map(|row| format!("{row}\n")).collect::<String>()).unwrap();
        conversations::import("claude", self.root.path(), &[path]).unwrap();
    }
    fn tenure(&self, since: &str) -> Tenure {
        Tenure { session: "main".into(), provider: "provider".into(), connected: Some("thread".into()), since: since.into(), until: None }
    }
}

#[rustfmt::skip]
fn asked() -> Asked {
    Asked { time: "2026-12-08T00:00:02.500Z".into(), event: "question".into(), words: Some("Question".into()),
        comments: vec![("terminal-a".into(), 0), ("terminal-b".into(), 0), ("terminal-c".into(), 0)] }
}

#[rustfmt::skip]
#[test]
fn answer_attachment_ignores_an_amended_utterance_and_a_reply_outside_the_tenure() {
    let f = Fixture::new();
    f.comment("terminal-a", "commander", "2026-12-08T00:00:00.000Z", &[]);
    f.comment("terminal-b", "commander", "2026-12-08T00:00:00.500Z", &[]);
    f.comment("terminal-c", "commander", "2026-12-08T00:00:00.600Z", &[]);
    f.amendment("amend-a", "terminal-a");
    f.log("question", "2026-12-08T00:00:02.000Z");
    let tenure = f.tenure("2026-12-08T00:00:00.000Z");
    let events = unheld(f.root.path(), &f.db, &tenure, vec![asked()]).unwrap();
    let reply = events.iter().find(|event| event.id.starts_with("terminal-reply-")).unwrap();
    assert_eq!(reply.answers, [("terminal-b".into(), 0), ("terminal-c".into(), 0)]);
    main_history::ensure_binds(&f.db).unwrap();
    for event in &events { write(&f.db, &tenure, event).unwrap(); }
    let linked: Vec<String> = f.db.prepare("SELECT source FROM workspace_message_outcomes WHERE kind='answered'").unwrap()
        .query_map([], |row| row.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap();
    assert_eq!(linked, ["terminal-b", "terminal-c"]);

    for (since, until, answer_at) in [
        ("2026-12-08T00:00:02.250Z", None, "2026-12-08T00:00:02.000Z"),
        ("2026-12-08T00:00:00.000Z", Some("2026-12-08T00:00:03.000Z"), "2026-12-08T00:00:04.000Z"),
    ] {
        let f = Fixture::new();
        f.log("question", answer_at);
        let mut tenure = f.tenure(since);
        tenure.until = until.map(str::to_owned);
        let mut boundary = asked();
        boundary.comments = vec![("terminal-q".into(), 0)];
        let events = unheld(f.root.path(), &f.db, &tenure, vec![boundary]).unwrap();
        assert!(events.iter().any(|event| event.body == "Question"));
        assert!(!events.iter().any(|event| event.id.starts_with("terminal-reply-")));
    }
}

#[rustfmt::skip]
#[test]
fn an_acknowledgement_keeps_the_answered_version_not_the_latest_amendment() {
    let f = Fixture::new();
    f.comment("terminal-word-1", "commander", "2026-12-08T00:00:01.000Z", &[]);
    f.comment("terminal-reply-1", "main", "2026-12-08T00:00:02.000Z", &[("terminal-word-1", 1)]);
    f.terminal_answer("terminal-answer-1", "terminal-word-1", "terminal-reply-1", 2);
    f.amendment("amend-1", "terminal-word-1");
    acknowledge_answered(&f.db, "2026-12-08T00:00:05.000Z").unwrap();
    let version: i64 = f.db.query_row("SELECT amendment FROM workspace_acknowledgements WHERE session='main' AND comment='terminal-word-1'", [], |row| row.get(0)).unwrap();
    assert_eq!(version, 2);
}
