use super::*;
use crate::{journal, storage, workspace::store};

#[test]
fn gate_retry_is_one_comment_per_report_and_one_attempt_per_commit() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let apply = |actor: &str, key: &str, command: Value| {
        let request =
            serde_json::from_value(json!({"actor":actor,"key":key,"command":command})).unwrap();
        store::apply(root, &request, "authenticated_workspace").unwrap();
    };
    apply(
        "commander",
        "reg",
        json!({"operation":"register","session":"main","engine":"codex","provider_session":"fixture","label":"Main"}),
    );
    apply(
        "commander",
        "open",
        json!({"operation":"open","title":"Retry","body":"Check","requirements":"Check","session":"main","consumer":"commander"}),
    );
    let db = storage::database(&root.join("journal.sqlite3")).unwrap();
    db.execute_batch("CREATE TABLE IF NOT EXISTS landing_gate_retry(task TEXT NOT NULL, commit_oid TEXT NOT NULL, attempts INTEGER NOT NULL, PRIMARY KEY(task,commit_oid)) STRICT;").unwrap();
    let first = "1".repeat(40);
    let second = "2".repeat(40);
    let work = |report: &str, commit: &str| Work {
        task: "ws-open-task".into(),
        report: report.into(),
        commit: commit.into(),
    };
    assert!(
        gate_retry(
            &db,
            root,
            "main",
            &work("r1", &first),
            "retry r1".into(),
            "spent r1".into()
        )
        .unwrap()
    );
    assert!(
        !gate_retry(
            &db,
            root,
            "main",
            &work("r1", &first),
            "retry r1".into(),
            "spent r1".into()
        )
        .unwrap()
    );
    assert!(
        !gate_retry(
            &db,
            root,
            "main",
            &work("r2", &first),
            "retry r2".into(),
            "spent r2".into()
        )
        .unwrap()
    );
    assert!(
        gate_retry(
            &db,
            root,
            "main",
            &work("r2", &second),
            "retry r2".into(),
            "spent r2".into()
        )
        .unwrap()
    );
    assert!(
        !gate_retry(
            &db,
            root,
            "main",
            &work("r3", &second),
            "retry r3".into(),
            "spent r3".into()
        )
        .unwrap()
    );
    let comments: i64 = db
            .query_row(
                "SELECT count(*) FROM workspace_comments WHERE thread='ws-open-task' AND id LIKE 'repair-%'",
                [],
                |r| r.get(0),
            )
            .unwrap();
    assert_eq!(comments, 2);
    let spent: Vec<String> = db
        .prepare("SELECT body FROM workspace_comments WHERE thread='ws-open-task' AND id LIKE 'landing-limit-%' ORDER BY sequence")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(|body| body.unwrap())
        .collect();
    assert_eq!(spent, ["spent r2", "spent r3"]);
    let _ = journal::store::SCHEMA_VERSION;
}

#[test]
fn a_ci_repair_says_what_became_of_the_same_tree_rerun() {
    let work = Work {
        task: "t".into(),
        report: "r".into(),
        commit: "c".into(),
    };
    let body = |rerun: Option<&str>| {
        let mut observed = json!({"ci":"failure","run_id":"9","failed_jobs":["rust"]});
        if let Some(rerun) = rerun {
            observed["rerun"] = json!(rerun);
        }
        retry_body(&work, &observed, 0, 0)
    };
    assert!(body(Some("9:1")).contains("같은 트리에서 한 번 재실행했지만 다시 실패했습니다"));
    assert!(body(Some("failed")).contains("재실행을 요청하지 못했습니다"));
    assert!(body(Some("unavailable")).contains("실행 식별자가 없어"));
    assert!(body(Some("expired")).contains("30분 안에 새 실행이 보이지 않았습니다"));
    assert!(body(None).contains("재실행하지 않았습니다"));
    assert!(body(Some("9:1")).contains("시험 실패: rust"));
}
