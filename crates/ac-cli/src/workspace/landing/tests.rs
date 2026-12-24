use super::*;
use serde_json::json;
use std::process::Command;

const HEAD: &str = "1111111111111111111111111111111111111111";

fn work() -> Work {
    Work {
        task: "task".into(),
        report: "report".into(),
        commit: HEAD.into(),
    }
}

#[test]
fn a_forked_descriptor_does_not_extend_the_previous_pass() {
    let dir = tempfile::tempdir().unwrap();
    let first = lock(dir.path()).unwrap();
    // Like a child between fork and exec, this descriptor shares the lock.
    let _inherited = first.0.try_clone().unwrap();
    assert!(lock(dir.path()).is_err());
    drop(first);
    let _next = lock(dir.path()).unwrap();
}

#[test]
fn review_replay_rejects_worker_comments_changed_verdicts_and_mismatched_receipts() {
    use crate::{storage, workspace::store};

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let apply = |key: &str, command: Value| {
        let request =
            serde_json::from_value(json!({"actor":"commander","key":key,"command":command}))
                .unwrap();
        store::apply(root, &request, "authenticated_workspace").unwrap();
    };
    apply(
        "register",
        json!({"operation":"register","session":"former","engine":"codex","provider_session":"fixture","label":"Former"}),
    );
    apply(
        "open",
        json!({"operation":"open","title":"Review","body":"Check","requirements":"Check","session":"former","consumer":"commander"}),
    );
    let work = Work {
        task: "ws-open-task".into(),
        ..work()
    };
    let db = storage::database(&root.join("journal.sqlite3")).unwrap();
    let snapshot: String = db
        .query_row(
            "SELECT digest FROM workspace_comments WHERE id='open'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let source = json!({"session":"ac.workspace","event":"open","snapshot":snapshot});
    let post = |actor: &str, detail: &str, verdict: &str| {
        repair::review_comment(
            &db,
            root,
            actor,
            &work,
            &json!({"review_detail":detail,"review":verdict}),
        )
    };
    // A participant can submit the exact key and text before becoming main.
    post("former", "worker text", "pass").unwrap();
    apply(
        "main",
        json!({"operation":"commission","role":"main","sessions":["former"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Fixture"}),
    );
    apply(
        "bind",
        json!({"operation":"bind","commission":"main","generation":0,"session":"former","reason":"Fixture","evidence":[{"reference":"fixture","observation":"Registered"}]}),
    );
    apply(
        "question",
        json!({"operation":"comment","thread":work.task,"body":"What happened?"}),
    );
    apply(
        "peer",
        json!({"operation":"register","session":"peer","engine":"codex","provider_session":"peer-session","label":"Peer"}),
    );
    apply(
        "other",
        json!({"operation":"open","title":"Other","body":"Check","requirements":"Check","session":"peer","consumer":"commander"}),
    );
    let other = Work {
        task: "ws-other-task".into(),
        ..work.clone()
    };
    let counts = || {
        let threads = crate::workspace::threads::all(&db).unwrap();
        let projection =
            crate::workspace::delivery::project(&db, None, &threads, None, true).unwrap();
        let count = |name: &str| {
            projection
                .pending
                .iter()
                .find(|p| p.thread == other.task && p.session == name)
                .map_or(0, |p| p.count)
        };
        (count("former"), count("peer"))
    };
    let before = counts();
    let request = |discussion: &str, records: Value| {
        let receipt = external::Receipt {
            evidence: json!({"reference":"review","observation":discussion}),
        };
        let (verdict, detail) =
            receipt.verdict(&json!({"comments":records}), &other.task, &other.report);
        assert_eq!(verdict, "unknown");
        let observed = json!({"review_request":detail});
        repair::review_comment(&db, root, "former", &other, &observed).unwrap();
        detail
    };
    let text = request("A", json!([]));
    let after = counts();
    let (id, digest): (String, String) = db
        .query_row(
            "SELECT id,digest FROM workspace_comments WHERE body=?1",
            [&text],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    let ack=serde_json::from_value(json!({"key":"notice-ack","actor":"former","command":{"operation":"acknowledge","thread":other.task,"comment":id,"digest":digest}})).unwrap();
    store::apply(root, &ack, "authenticated_workspace").unwrap();
    assert_eq!((after, counts()), ((before.0 + 1, before.1), before));
    let unknown = json!([{"thread":other.task,"report":other.report,"landing_review":true,"main_at_write":true,"sequence":42,
        "body":json!({"verdict":"unknown","review":{"reference":"review","observation":"B"}}).to_string()}]);
    request("B", json!([]));
    request("A", unknown.clone());
    request("A", unknown);
    assert_eq!(counts(), (before.0 + 1, before.1));
    // A busy main can decide from the board before its next typed delivery.
    // Keep the other discussion and the conversation history, even across a new poll.
    db.execute_batch("SAVEPOINT decision").unwrap();
    let decision = |key: &str, verdict: &str, report: &str, main: bool, discussion: &str| {
        let body =
            json!({"review":{"reference":"review","observation":discussion},"verdict":verdict});
        db.execute(
            "INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest,report)
             SELECT ?1,thread,'former',?2,recorded_at,json_set(source,'$.kind','landing_review','$.record.main',json(?3)),digest,?4
             FROM workspace_comments WHERE id='other'",
            rusqlite::params![key,body.to_string(),main.to_string(),report],
        ).unwrap();
    };
    let selected = || crate::workspace::delivery::selected_ids(&db, &other.task, "former");
    let fresh = |discussion: &str, at: i64| {
        let latest = json!([{"thread":other.task,"report":other.report,"landing_review":true,"main_at_write":true,"sequence":at}]);
        let text = request(discussion, latest);
        format!("review-needed-{}", storage::digest(text.as_bytes()))
    };
    let initial = selected();
    let [a] = initial.as_slice() else {
        panic!("{initial:?}")
    };
    decision("other-report", "pass", "unrelated", true, "A");
    decision("worker-pass", "pass", &other.report, false, "A");
    decision("replaced-pass", "pass", &other.report, true, "B");
    assert_eq!(selected(), initial);
    decision("main-pass", "pass", &other.report, true, "A");
    assert!(selected().is_empty());
    let edit = |comment: &str| {
        db.execute("INSERT INTO workspace_amendments(id,comment,body,recorded_at,source,digest)
            SELECT 'edit-'||id,id,body,recorded_at,source,digest FROM workspace_comments WHERE id=?1", [comment]).unwrap()
    };
    edit("main-pass");
    assert_eq!(selected(), initial);
    decision("uncertain", "unknown", &other.report, true, "A");
    assert_eq!(selected(), initial);
    decision("blocked", "blocker", &other.report, true, "A");
    assert!(selected().is_empty());
    let at = db.last_insert_rowid();
    let requests = ["C", "D", "E"].map(|discussion| fresh(discussion, at));
    assert_eq!(selected(), requests[2..]);
    decision("new-pass", "pass", &other.report, true, "E");
    let at = db.last_insert_rowid();
    assert!(selected().is_empty());
    edit(&requests[0]);
    assert_eq!(selected(), requests[..1]);
    let restored = fresh("A", at);
    assert_ne!(&restored, a);
    assert_eq!(selected(), [requests[0].clone(), restored]);
    for (from, to) in [
        (r#":"review""#, r#":"another""#),
        (&other.report, "another"),
    ] {
        assert_ne!(
            external::subject(&text),
            external::subject(&text.replace(from, to))
        );
    }
    db.execute_batch("ROLLBACK TO decision; RELEASE decision")
        .unwrap();
    post("former", "main text", "pass").unwrap();
    assert!(
        crate::workspace::owed::all(&db)
            .unwrap()
            .iter()
            .any(|r| r.comment == "question")
    );
    for result in [
        post("former", "worker text", "pass"),
        post("successor", "worker text", "pass"),
        post("successor", "main text", "blocker"),
    ] {
        assert_eq!(result.unwrap_err().to_string(), storage::DIFFERENT_INPUT);
    }
    post("successor", "main text", "pass").unwrap();
    let key: String = db
        .query_row(
            "SELECT id FROM workspace_comments WHERE body LIKE '%main text'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let delete = "DELETE FROM workspace_comments WHERE id=?1";
    let mutations: &[&[&str]] = &[
        &[
            "UPDATE workspace_requests SET receipt=json_set(receipt,'$.result.thread','other') WHERE key=?1",
        ],
        &["UPDATE workspace_comments SET body='other' WHERE id=?1"],
        &["UPDATE workspace_comments SET thread='other' WHERE id=?1"],
        &["DELETE FROM workspace_requests WHERE key=?1"],
        &[delete],
        &[
            delete,
            "UPDATE workspace_requests SET receipt='{}' WHERE key=?1",
        ],
    ];
    for changes in mutations {
        db.execute_batch("SAVEPOINT damage").unwrap();
        for statement in *changes {
            assert_eq!(db.execute(statement, [&key]).unwrap(), 1);
        }
        for main in ["former", "successor"] {
            assert_eq!(
                post(main, "main text", "pass").unwrap_err().to_string(),
                storage::DIFFERENT_INPUT,
                "{main} {changes:?}"
            );
        }
        db.execute_batch("ROLLBACK TO damage; RELEASE damage")
            .unwrap();
    }
    let amendment = serde_json::from_value(json!({"key":"edit","actor":"former","command":{
        "operation":"amend","thread":work.task,"comment":key,"body":"Clarified"}}))
    .unwrap();
    store::apply(root, &amendment, "authenticated_workspace").unwrap();
    post("successor", "main text", "pass").unwrap();
    assert_eq!(
        crate::workspace::amendments::latest(&db, &key)
            .unwrap()
            .unwrap()
            .body,
        "Clarified"
    );
}

#[test]
fn timed_out_provider_kills_descendant_before_delayed_effect() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("provider");
    let effect = dir.path().join("effect");
    crate::process_support::fixture(&script, "unit-delay");
    assert!(
        bounded_for(
            Command::new(script),
            b"",
            std::time::Duration::from_millis(200)
        )
        .is_err()
    );
    std::thread::sleep(std::time::Duration::from_millis(1200));
    assert!(
        !effect.exists(),
        "nested child performed an effect after timeout"
    );
}

mod provider_tests;
