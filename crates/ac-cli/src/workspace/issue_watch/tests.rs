use super::{parse_issue_url, tick_at};
use crate::workspace::{delivery, store, threads, types::Request};
use serde_json::{Value, json};
use std::{fs, path::PathBuf};

mod pagination_tests;
mod transport_tests;

const URL: &str = "https://github.com/example/project/issues/42";

fn comment(id: u64, updated: &str, body: &str) -> Value {
    json!({"id":id,"user":{"login":"grok"},"updated_at":updated,"body":body,"html_url":format!("https://github.com/example/project/issues/42#issuecomment-{id}")})
}

fn state(comments: Vec<Value>) -> Value {
    json!({"fail":null,"issues":{"example/project#42":{"state":"open","closed_at":null,"comments":comments}}})
}

struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    fake: PathBuf,
    state: PathBuf,
}

impl Fixture {
    fn new(initial: Value) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        let fake = bin.join("gh");
        crate::test_process::fixture(&fake, "github-issue-watch");
        let state = bin.join("issue-watch.json");
        fs::write(&state, initial.to_string()).unwrap();
        let root = dir.path().join("store");
        store::initialize(&root).unwrap();
        Self {
            _dir: dir,
            root,
            fake,
            state,
        }
    }
    fn apply(&self, key: &str, actor: &str, command: Value) -> crate::workspace::Result<Value> {
        let request: Request =
            serde_json::from_value(json!({"key":key,"actor":actor,"command":command}))
                .unwrap_or_else(|error| panic!("{key}: {error}: {command}"));
        store::apply_with_gh(&self.root, &request, "authenticated_workspace", &self.fake)
    }
    fn set_state(&self, value: Value) {
        fs::write(&self.state, value.to_string()).unwrap();
    }
    fn db(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.root.join("journal.sqlite3")).unwrap()
    }
    fn open(&self) {
        let id = "worker-a";
        self.apply(&format!("register-{id}"), "commander", json!({"operation":"register","session":id,"engine":"codex","provider_session":format!("fixture-{id}"),"label":id})).unwrap();
        self.apply("open", "commander", json!({"operation":"open","title":"Linked issue task","body":"Wait for issue comments","requirements":"1. Counterexample: a linked issue comment needs the user to relay it.","session":"worker-a","consumer":"commander"})).unwrap();
        self.apply("repo", "commander", json!({"operation":"repository","slug":"example","remote":"https://github.com/example/project.git","reason":"fixture"})).unwrap();
    }
    fn ask_at(
        &self,
        key: &str,
        actor: &str,
        thread: &str,
        url: &str,
        body: &str,
    ) -> crate::workspace::Result<Value> {
        let basis = {
            let db = self.db();
            threads::basis(&db, thread).unwrap()
        };
        self.apply(key, actor, json!({"operation":"question","thread":thread,"basis":basis,"body":body,"options":[],"respondent":"commander","affects":[],"about":{"kind":"issue","id":url}}))
    }
    fn ask_as(&self, key: &str, actor: &str, body: &str) -> crate::workspace::Result<Value> {
        self.ask_at(key, actor, "ws-open-task", URL, body)
    }
    fn ask(&self, key: &str) -> crate::workspace::Result<Value> {
        self.ask_as(
            key,
            "commander",
            &format!("Wait for the linked issue answer ({key})"),
        )
    }
    fn calls(&self) -> usize {
        fs::read_to_string(self.fake.parent().unwrap().join("issue-watch-calls"))
            .unwrap_or_default()
            .lines()
            .count()
    }
    fn notices(&self) -> Vec<(String, String, String)> {
        let db = self.db();
        let mut statement = db.prepare("SELECT id,thread,body FROM workspace_comments WHERE json_extract(source,'$.kind')='issue_comment' ORDER BY sequence").unwrap();
        statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .map(|row| row.unwrap())
            .collect()
    }
    fn watch(&self, question: &str) -> Value {
        let db = self.db();
        let row: String = db.query_row("SELECT json_object('baseline',json(baseline),'stopped_at',stopped_at,'stop_reason',stop_reason,'attempted_at',attempted_at,'failed_attempts',failed_attempts,'last_error',last_error) FROM workspace_issue_watches WHERE question=?1", [question], |row| row.get(0)).unwrap();
        serde_json::from_str(&row).unwrap()
    }
    fn pending(&self) -> Vec<Value> {
        let db = self.db();
        let all = threads::all(&db).unwrap();
        let projection = delivery::project(&db, Some("worker-a"), &all, None, true).unwrap();
        serde_json::to_value(projection.pending)
            .unwrap()
            .as_array()
            .unwrap()
            .clone()
    }
}

#[test]
fn issue_url_parser_accepts_only_canonical_issue_links() {
    let parsed = parse_issue_url(URL).unwrap();
    assert_eq!(parsed.repository, "example/project");
    assert_eq!(parsed.number, 42);
    for bad in [
        "https://github.com/example/project/pull/42",
        "http://github.com/x/y/issues/1",
        "https://github.com/x/y/issues/0",
        "https://github.com/x/y/issues/01",
        "https://github.com/x/y/issues/1/",
    ] {
        assert!(parse_issue_url(bad).is_err(), "{bad}");
    }
}

#[test]
fn linked_issue_new_and_edited_comments_notify_once_and_next_question_ignores_old_answer() {
    let f = Fixture::new(state(vec![comment(
        10,
        "2026-12-20T00:00:00Z",
        "old answer",
    )]));
    f.open();
    let asked = f.ask("ask-q1").unwrap();
    assert_eq!(asked["result"]["about"], json!({"kind":"issue","id":URL}));
    f.set_state(state(vec![
        comment(10, "2026-12-20T00:00:00Z", "old answer"),
        comment(11, "2026-12-20T00:01:00Z", "new answer"),
    ]));
    tick_at(&f.root, &f.fake, Some(1000)).unwrap();
    let rows = f.notices();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].1, "ws-open-task");
    assert!(rows[0].2.contains("new answer"));
    assert!(
        f.pending()
            .iter()
            .any(|row| row["thread"] == "ws-open-task" && row["count"].as_u64().unwrap() >= 1)
    );
    let calls = fs::read_to_string(f.fake.parent().unwrap().join("issue-watch-calls")).unwrap();
    let before = calls.lines().count();
    tick_at(&f.root, &f.fake, Some(1001)).unwrap();
    let calls = fs::read_to_string(f.fake.parent().unwrap().join("issue-watch-calls")).unwrap();
    assert_eq!(
        calls.lines().count(),
        before,
        "throttled pass must not call gh"
    );
    tick_at(&f.root, &f.fake, Some(1031)).unwrap();
    assert_eq!(f.notices().len(), 1, "same version must not duplicate");

    f.set_state(state(vec![
        comment(10, "2026-12-20T00:00:00Z", "old answer"),
        comment(11, "2026-12-20T00:01:00Z", "edited answer"),
    ]));
    tick_at(&f.root, &f.fake, Some(1062)).unwrap();
    let rows = f.notices();
    assert_eq!(rows.len(), 2, "edited version notifies: {rows:?}");
    assert!(rows[1].2.contains("edited answer"));
    assert!(f.watch("ask-q1")["stopped_at"].is_null());

    let _ = f.ask("ask-q2").unwrap();
    assert!(
        !f.watch("ask-q1")["stopped_at"].is_null(),
        "replaced watch stops"
    );
    f.set_state(state(vec![
        comment(10, "2026-12-20T00:00:00Z", "old answer"),
        comment(11, "2026-12-20T00:01:00Z", "edited answer"),
        comment(12, "2026-12-20T00:02:00Z", "answer for second question"),
    ]));
    tick_at(&f.root, &f.fake, Some(1093)).unwrap();
    let rows = f.notices();
    assert_eq!(rows.len(), 3, "only q2 new comment: {rows:?}");
    assert!(rows[2].2.contains("answer for second question"));
    assert!(!rows.iter().any(|row| row.2.contains("old answer")));
    f.set_state(state(vec![
        comment(10, "2026-12-20T00:00:00Z", "old answer"),
        comment(11, "2026-12-20T00:01:00Z", "edited old answer after q2"),
        comment(12, "2026-12-20T00:02:00Z", "answer for second question"),
    ]));
    tick_at(&f.root, &f.fake, Some(1124)).unwrap();
    assert_eq!(
        f.notices().len(),
        3,
        "pre-baseline comment edits do not notify q2"
    );
}

#[test]
fn read_failure_backs_off_without_advancing_baseline_and_closed_issue_stops() {
    let f = Fixture::new(state(vec![comment(10, "2026-12-20T00:00:00Z", "baseline")]));
    f.open();
    f.ask("ask-q1").unwrap();
    let mut failed = state(vec![comment(10, "2026-12-20T00:00:00Z", "baseline")]);
    failed["fail"] = json!("HTTP 500: temporary failure");
    f.set_state(failed);
    tick_at(&f.root, &f.fake, Some(2000)).unwrap();
    let watch = f.watch("ask-q1");
    assert_eq!(watch["failed_attempts"], 1);
    assert_eq!(watch["attempted_at"], 2000);
    tick_at(&f.root, &f.fake, Some(2010)).unwrap();
    assert_eq!(
        f.watch("ask-q1")["failed_attempts"],
        1,
        "backoff skips before due"
    );

    f.set_state(state(vec![
        comment(10, "2026-12-20T00:00:00Z", "baseline"),
        comment(11, "2026-12-20T00:03:00Z", "arrived while failing"),
    ]));
    tick_at(&f.root, &f.fake, Some(2060)).unwrap();
    let rows = f.notices();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].2.contains("arrived while failing"));
    assert_eq!(f.watch("ask-q1")["failed_attempts"], 0);
    assert!(f.watch("ask-q1")["last_error"].is_null());

    let mut closed = state(vec![
        comment(10, "2026-12-20T00:00:00Z", "baseline"),
        comment(11, "2026-12-20T00:03:00Z", "arrived while failing"),
    ]);
    closed["issues"]["example/project#42"]["state"] = json!("closed");
    f.set_state(closed);
    tick_at(&f.root, &f.fake, Some(2090)).unwrap();
    assert_eq!(f.watch("ask-q1")["stop_reason"], "issue_closed");
    assert!(!f.watch("ask-q1")["stopped_at"].is_null());
    let mut reopened = state(vec![
        comment(10, "2026-12-20T00:00:00Z", "baseline"),
        comment(11, "2026-12-20T00:03:00Z", "arrived while failing"),
        comment(12, "2026-12-20T00:04:00Z", "after reopen"),
    ]);
    reopened["issues"]["example/project#42"]["state"] = json!("open");
    f.set_state(reopened);
    tick_at(&f.root, &f.fake, Some(2150)).unwrap();
    assert_eq!(f.notices().len(), 1, "closed issue never reopens");
}

#[test]
fn stale_question_and_answer_stop_notifications_and_pending_delivery() {
    let f = Fixture::new(state(vec![comment(10, "2026-12-20T00:00:00Z", "baseline")]));
    f.open();
    f.ask("ask-q1").unwrap();
    f.set_state(state(vec![
        comment(10, "2026-12-20T00:00:00Z", "baseline"),
        comment(11, "2026-12-20T00:01:00Z", "new"),
    ]));
    tick_at(&f.root, &f.fake, Some(3000)).unwrap();
    assert_eq!(f.notices().len(), 1);
    let before: u64 = f
        .pending()
        .iter()
        .map(|row| row["count"].as_u64().unwrap())
        .sum();
    assert!(
        before >= 2,
        "question and notice are pending: {:?}",
        f.pending()
    );

    f.apply("withdraw", "commander", json!({"operation":"withdraw_question","thread":"ws-open-task","question":"ask-q1","reason":"user confirmed done"})).unwrap();
    assert_eq!(f.watch("ask-q1")["stop_reason"], "withdrawn");
    let after: u64 = f
        .pending()
        .iter()
        .map(|row| row["count"].as_u64().unwrap())
        .sum();
    assert_eq!(
        after + 1,
        before,
        "stopped notice is not pending: {:?}",
        f.pending()
    );
    f.set_state(state(vec![
        comment(10, "2026-12-20T00:00:00Z", "baseline"),
        comment(11, "2026-12-20T00:01:00Z", "new"),
        comment(12, "2026-12-20T00:02:00Z", "after stop"),
    ]));
    tick_at(&f.root, &f.fake, Some(3100)).unwrap();
    assert_eq!(f.notices().len(), 1);
}

#[test]
fn stale_question_stops_watch_and_new_comments_do_not_notify() {
    let f = Fixture::new(state(vec![comment(10, "2026-12-20T00:00:00Z", "baseline")]));
    f.open();
    f.ask("ask-q1").unwrap();
    f.apply("revise", "commander", json!({"operation":"revise","task":"ws-open-task","expected":{"mission_revision":1,"revision":1,"generation":0},"title":"Linked issue task","requirements":"1. Counterexample: changed requirements make the old wait stale.","consumer":"commander","reason":"changed premise"})).unwrap();
    assert_eq!(f.watch("ask-q1")["stop_reason"], "stale");
    f.set_state(state(vec![
        comment(10, "2026-12-20T00:00:00Z", "baseline"),
        comment(11, "2026-12-20T00:01:00Z", "new"),
    ]));
    tick_at(&f.root, &f.fake, Some(3200)).unwrap();
    assert!(f.notices().is_empty());
}

#[test]
fn unregistered_repository_and_pull_request_links_are_refused() {
    let f = Fixture::new(state(Vec::new()));
    let id = "worker-a";
    f.apply(&format!("register-{id}"), "commander", json!({"operation":"register","session":id,"engine":"codex","provider_session":format!("fixture-{id}"),"label":id})).unwrap();
    f.apply("open", "commander", json!({"operation":"open","title":"Linked issue task","body":"Wait","requirements":"1. Counterexample: refusal needs a linked issue.","session":"worker-a","consumer":"commander"})).unwrap();
    assert!(f.ask("unregistered").is_err());
    f.apply("repo", "commander", json!({"operation":"repository","slug":"example","remote":"https://github.com/example/project.git","reason":"fixture"})).unwrap();
    let mut pr = state(Vec::new());
    pr["issues"]["example/project#42"]["pull_request"] = json!(true);
    f.set_state(pr);
    assert!(f.ask("pr").is_err());
}

#[test]
fn reuse_does_not_read_github_and_main_question_gets_a_main_conversation_copy() {
    let f = Fixture::new(state(vec![comment(10, "2026-12-20T00:00:00Z", "baseline")]));
    f.open();
    let body = "Wait for the linked issue answer (ask-q1)";
    f.ask_as("ask-q1", "commander", body).unwrap();
    let before = f.calls();
    let reused = f.ask_as("ask-q1-reuse", "commander", body).unwrap();
    assert_eq!(reused["result"]["id"], "ask-q1");
    assert_eq!(f.calls(), before, "same-content reuse reads no GitHub");

    let db = f.db();
    let (event, snapshot): (String, String) = db
        .query_row(
            "SELECT id,digest FROM workspace_comments WHERE actor='commander' ORDER BY sequence LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    let source = json!({"session":"ac.workspace","event":event,"snapshot":snapshot});
    drop(db);
    f.apply(
        "main-commission",
        "commander",
        json!({"operation":"commission","role":"main","sessions":["worker-a"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"fixture main"}),
    )
    .unwrap();
    f.apply(
        "bind-main",
        "worker-a",
        json!({"operation":"bind","commission":"main-commission","generation":0,"session":"worker-a","reason":"fixture main","evidence":[{"reference":"fixture","observation":"worker-a is registered."}]}),
    )
    .unwrap();
    f.apply(
        "withdraw",
        "commander",
        json!({"operation":"withdraw_question","thread":"ws-open-task","question":"ask-q1","reason":"replaced for main copy test"}),
    )
    .unwrap();
    f.set_state(state(vec![comment(10, "2026-12-20T00:00:00Z", "baseline")]));
    f.ask_as("ask-main", "worker-a", "Main asks from the task thread")
        .unwrap();
    f.set_state(state(vec![
        comment(10, "2026-12-20T00:00:00Z", "baseline"),
        comment(11, "2026-12-20T00:02:00Z", "answer to main"),
    ]));
    tick_at(&f.root, &f.fake, Some(5000)).unwrap();
    let db = f.db();
    let mut statement = db
        .prepare("SELECT DISTINCT thread FROM workspace_comments WHERE json_extract(source,'$.kind')='issue_comment' AND json_extract(source,'$.record.issue_comment.question')='ask-main' ORDER BY thread")
        .unwrap();
    let threads: Vec<String> = statement
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(|row| row.unwrap())
        .collect();
    assert_eq!(
        threads.len(),
        2,
        "owner and main conversation copies: {threads:?}"
    );
    assert!(threads.contains(&"ws-open-task".to_string()));
    assert!(threads.iter().any(|thread| thread != "ws-open-task"));
}

#[test]
fn simultaneous_comments_on_two_issues_reach_only_their_own_questions() {
    let mut initial = state(vec![comment(10, "2026-12-20T00:00:00Z", "baseline")]);
    initial["issues"]["example/project#43"] = json!({
        "state": "open",
        "closed_at": null,
        "comments": [comment(20, "2026-12-20T00:00:00Z", "other baseline")]
    });
    let f = Fixture::new(initial);
    f.open();
    f.apply(
        "open2",
        "commander",
        json!({"operation":"open","title":"Second task","body":"Wait for issue 43","requirements":"1. Counterexample: a comment on another issue is mixed in.","session":"worker-a","consumer":"commander"}),
    )
    .unwrap();
    let url43 = "https://github.com/example/project/issues/43";
    f.ask_at(
        "ask-42",
        "commander",
        "ws-open-task",
        URL,
        "Wait for issue 42",
    )
    .unwrap();
    f.ask_at(
        "ask-43",
        "commander",
        "ws-open2-task",
        url43,
        "Wait for issue 43",
    )
    .unwrap();
    let mut changed = state(vec![
        comment(10, "2026-12-20T00:00:00Z", "baseline"),
        comment(11, "2026-12-20T00:01:00Z", "comment only on 42"),
    ]);
    changed["issues"]["example/project#43"] = json!({
        "state": "open",
        "closed_at": null,
        "comments": [
            comment(20, "2026-12-20T00:00:00Z", "other baseline"),
            comment(21, "2026-12-20T00:01:00Z", "comment only on 43")
        ]
    });
    f.set_state(changed);
    tick_at(&f.root, &f.fake, Some(6000)).unwrap();
    let db = f.db();
    let mut statement = db
        .prepare("SELECT thread,json_extract(source,'$.record.issue_comment.number'),body FROM workspace_comments WHERE json_extract(source,'$.kind')='issue_comment' ORDER BY sequence")
        .unwrap();
    let rows: Vec<(String, i64, String)> = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .unwrap()
        .map(|row| row.unwrap())
        .collect();
    let on42: Vec<_> = rows.iter().filter(|(_, number, _)| *number == 42).collect();
    let on43: Vec<_> = rows.iter().filter(|(_, number, _)| *number == 43).collect();
    assert_eq!(on42.len(), 1, "{rows:?}");
    assert_eq!(on43.len(), 1, "{rows:?}");
    assert_eq!(on42[0].0, "ws-open-task");
    assert_eq!(on43[0].0, "ws-open2-task");
    assert!(on42[0].2.contains("only on 42"));
    assert!(!on42[0].2.contains("only on 43"));
    assert!(on43[0].2.contains("only on 43"));
    assert!(!on43[0].2.contains("only on 42"));
}

#[test]
fn closed_issue_with_failing_comment_read_stops_without_fetching_comments() {
    let f = Fixture::new(state(vec![comment(10, "2026-12-20T00:00:00Z", "baseline")]));
    f.open();
    f.ask("ask-q1").unwrap();
    let before = f.calls();
    let mut closed = state(vec![
        comment(10, "2026-12-20T00:00:00Z", "baseline"),
        comment(11, "2026-12-20T00:01:00Z", "arrived while closed"),
    ]);
    closed["issues"]["example/project#42"]["state"] = json!("closed");
    closed["fail_comments"] = json!("HTTP 500: comment listing failed");
    f.set_state(closed);
    tick_at(&f.root, &f.fake, Some(2000)).unwrap();
    let watch = f.watch("ask-q1");
    assert_eq!(watch["stop_reason"], "issue_closed");
    assert!(!watch["stopped_at"].is_null());
    assert_eq!(f.calls(), before + 1, "closed issue reads no comments");
    let mut reopened = state(vec![
        comment(10, "2026-12-20T00:00:00Z", "baseline"),
        comment(11, "2026-12-20T00:01:00Z", "arrived while closed"),
        comment(12, "2026-12-20T00:02:00Z", "after reopen"),
    ]);
    reopened["issues"]["example/project#42"]["state"] = json!("open");
    f.set_state(reopened);
    tick_at(&f.root, &f.fake, Some(2060)).unwrap();
    assert_eq!(f.notices().len(), 0, "reopened issue does not notify");
    assert_eq!(f.calls(), before + 1, "stopped watch is not polled");
}
