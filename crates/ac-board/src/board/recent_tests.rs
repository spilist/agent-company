use super::*;
use crate::{journal, storage};
use ac_threads::threads::main_history;
use serde_json::json;

#[rustfmt::skip]
fn said(id: &str) -> Said {
    Said { id: id.into(), thread: "thread".into(), at: "2026-12-08T00:00:00.000Z".into(),
        text: String::new(), about: String::new(), relayed: None, answer: None,
        owner: None, promises: Vec::new(), work: Vec::new(), done: false }
}

#[rustfmt::skip]
fn post(db: &Connection, id: &str, actor: &str) {
    let source = json!({"kind":"message","record":{"actor":actor}}).to_string();
    let digest = storage::digest(source.as_bytes());
    db.execute("INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) VALUES (?1,'thread',?2,?1,'2026-12-08T00:00:00.000Z',?3,?4)", params![id, actor, source, digest]).unwrap();
    let request = json!({"key":id,"actor":actor,"command":{"operation":"comment","thread":"thread","body":id}}).to_string();
    let receipt = json!({"key":id,"recorded_at":"2026-12-08T00:00:00.000Z","result":{}}).to_string();
    db.execute("INSERT INTO workspace_requests(key,request,receipt) VALUES (?1,?2,?3)", params![id, request, receipt]).unwrap();
}

#[rustfmt::skip]
#[test]
fn an_answer_belongs_to_its_linked_utterance_not_another_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = storage::database(&dir.path().join("journal.sqlite3")).unwrap();
    journal::store::begin(&mut db).unwrap().commit().unwrap();
    db.execute_batch("CREATE TABLE workspace_answer_reads(actor TEXT,comment TEXT,version INTEGER,PRIMARY KEY(actor,comment)); INSERT INTO workspace_answer_reads VALUES ('','',0);").unwrap();
    db.execute("INSERT INTO workspace_sessions(id,document) VALUES ('main',?1)", [json!({"provider_session":"provider"}).to_string()]).unwrap();
    db.execute("INSERT INTO workspace_threads(id,target_key,target,revision,generation,session,route_role) VALUES ('thread','thread','{}',1,1,'main','main')", []).unwrap();
    for (id, actor) in [("terminal-a", "commander"), ("terminal-b", "commander"), ("terminal-reply-1", "main")] { post(&db, id, actor); }
    let request = json!({"key":"terminal-answer-1","actor":"main","command":{"operation":"message_outcome"}}).to_string();
    let receipt = json!({"key":"terminal-answer-1","recorded_at":"2026-12-08T00:00:01.000Z","result":{"amendment":0}}).to_string();
    db.execute("INSERT INTO workspace_requests(key,request,receipt) VALUES ('terminal-answer-1',?1,?2)", params![request, receipt]).unwrap();
    db.execute("INSERT INTO workspace_message_outcomes(id,thread,source,kind,reference,reason) VALUES ('terminal-answer-1','thread','terminal-b','answered','terminal-reply-1',NULL)", []).unwrap();
    main_history::ensure(&db).unwrap();
    assert!(answer(&db, "commander", &said("terminal-a"), (0, i64::MAX)).unwrap().is_none());
    assert_eq!(answer(&db, "commander", &said("terminal-b"), (0, i64::MAX)).unwrap().unwrap().id, "terminal-reply-1");
}
