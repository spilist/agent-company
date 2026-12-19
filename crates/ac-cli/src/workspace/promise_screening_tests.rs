use super::promise_detection::{Assessment, Classification, Judge};
use super::promise_findings;
use super::promise_screening::screen;
use super::store;
use super::types::Request;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;

pub(super) fn apply(root: &Path, key: &str, actor: &str, command: Value) -> Value {
    let request: Request = serde_json::from_value(json!({
        "key": key,
        "actor": actor,
        "command": command
    }))
    .unwrap();
    store::apply(root, &request, "local_administration").unwrap()
}

pub(super) fn register(root: &Path, session: &str) {
    apply(
        root,
        &format!("register-{session}"),
        "commander",
        json!({
            "operation": "register",
            "session": session,
            "engine": "codex",
            "provider_session": format!("native-{session}"),
            "label": session
        }),
    );
}

pub(super) fn main_thread(root: &Path, key: &str, body: &str) -> String {
    let receipt = apply(
        root,
        key,
        "commander",
        json!({
            "operation": "discuss",
            "target": {"kind": "main"},
            "body": body,
            "follow_up": null,
            "session": null,
            "images": null,
            "image_releases": null
        }),
    );
    receipt["result"]["thread"].as_str().unwrap().to_owned()
}

pub(super) fn comment(root: &Path, key: &str, actor: &str, thread: &str, body: &str) {
    apply(
        root,
        key,
        actor,
        json!({
            "operation": "comment",
            "thread": thread,
            "body": body,
            "opinion_only": null,
            "landing_review": null,
            "request_reply": null,
            "reply_digest": null,
            "images": null,
            "image_releases": null,
            "in_reply_to": null,
            "outcome": null,
            "reason": null,
            "report": null
        }),
    );
}

pub(super) struct Fake {
    pub(super) calls: RefCell<Vec<String>>,
    answers: HashMap<String, (Classification, f64)>,
    fail: bool,
}

impl Fake {
    pub(super) fn new(answers: &[(&str, Classification, f64)]) -> Self {
        Self {
            calls: RefCell::new(Vec::new()),
            answers: answers
                .iter()
                .map(|(text, class, probability)| ((*text).to_owned(), (*class, *probability)))
                .collect(),
            fail: false,
        }
    }
    fn failing() -> Self {
        Self {
            calls: RefCell::new(Vec::new()),
            answers: HashMap::new(),
            fail: true,
        }
    }
}

impl Judge for Fake {
    fn assess(&self, text: &str) -> super::Result<Assessment> {
        if self.fail {
            return Err("judge unavailable".into());
        }
        self.calls.borrow_mut().push(text.to_owned());
        let (classification, probability) = self
            .answers
            .get(text)
            .copied()
            .unwrap_or((Classification::NotPromise, 0.1));
        Ok(Assessment {
            classification,
            probability,
        })
    }
}

pub(super) fn shown(root: &Path) -> Value {
    serde_json::to_value(store::show(root, None, None).unwrap()).unwrap()
}

pub(super) fn promise(root: &Path, key: &str, thread: &str, source: &str, body: &str) {
    apply(
        root,
        key,
        "worker-a",
        json!({
            "operation": "promise",
            "thread": thread,
            "body": body,
            "source": source,
            "source_observation": null,
            "deadline": "2099-12-20T00:00:00Z",
            "outcome_kind": null,
            "outcome_reference": null,
            "outcome_phase": null
        }),
    );
}

#[test]
fn screens_once_projects_a_finding_and_dismisses_without_creating_a_promise() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    register(root, "worker-a");
    register(root, "worker-b");
    let thread = main_thread(root, "req", "Please fix the board.");
    comment(root, "says-a", "worker-a", &thread, "I will fix the board.");
    let judge = Fake::new(&[("I will fix the board.", Classification::Promise, 0.91)]);
    screen(root, &judge, "eval-a").unwrap();
    assert_eq!(judge.calls.borrow().len(), 1);
    let view = shown(root);
    assert_eq!(view["promise_findings"].as_array().unwrap().len(), 1);
    let finding = &view["promise_findings"][0];
    assert_eq!(finding["status"], "open");
    assert_eq!(finding["source"]["event"], "req");
    assert_eq!(finding["utterance_text"], "I will fix the board.");
    assert!(
        finding["command"]
            .as_str()
            .unwrap()
            .contains("ac workspace promise ws-req-thread")
    );
    assert!(
        finding["command"]
            .as_str()
            .unwrap()
            .contains("--utterance says-a")
    );
    screen(root, &judge, "eval-a").unwrap();
    assert_eq!(judge.calls.borrow().len(), 1);
    assert_eq!(shown(root)["promise_findings"].as_array().unwrap().len(), 1);
    let db = crate::storage::read_database(&root.join("journal.sqlite3")).unwrap();
    let threads = super::threads::all(&db).unwrap();
    let strict = promise_findings::project(&db, root, &threads, 0.95).unwrap();
    assert_eq!(strict[0].status, "below_threshold");
    let lenient = promise_findings::project(&db, root, &threads, 0.8).unwrap();
    assert_eq!(lenient[0].status, "open");
    let id = finding["id"].as_str().unwrap().to_owned();
    apply(
        root,
        "dismiss-1",
        "worker-b",
        json!({
            "operation": "dismiss_promise_finding",
            "thread": thread,
            "finding": id,
            "reason": "This was a status update, not a commitment."
        }),
    );
    let view = shown(root);
    assert_eq!(view["promise_findings"][0]["status"], "dismissed");
    assert_eq!(
        view["promise_findings"][0]["disposition_reason"],
        "This was a status update, not a commitment."
    );
    assert!(view["promises"].as_array().unwrap().is_empty());
}

#[test]
fn a_recorded_promise_suppresses_only_the_same_utterance_and_interpretations_suppress_their_source()
{
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    register(root, "worker-a");
    let thread = main_thread(root, "req", "Please do both.");
    comment(root, "says-a", "worker-a", &thread, "I will do A.");
    comment(root, "says-b", "worker-a", &thread, "I will do B.");
    promise(root, "record-a", &thread, "req", "I will do A.");
    let judge = Fake::new(&[
        ("I will do A.", Classification::Promise, 0.9),
        ("I will do B.", Classification::Promise, 0.9),
    ]);
    screen(root, &judge, "eval-recorded").unwrap();
    assert_eq!(judge.calls.borrow().as_slice(), ["I will do B.".to_owned()]);
    let view = shown(root);
    let findings = view["promise_findings"].as_array().unwrap();
    assert_eq!(findings.iter().filter(|f| f["status"] == "open").count(), 1);
    assert!(
        findings
            .iter()
            .any(|f| f["utterance_text"] == "I will do B." && f["status"] == "open")
    );
    let dir2 = tempfile::tempdir().unwrap();
    let root2 = dir2.path();
    register(root2, "worker-a");
    let thread2 = main_thread(root2, "req2", "Please make a task.");
    comment(
        root2,
        "says-c",
        "worker-a",
        &thread2,
        "I will make the task.",
    );
    let db = Connection::open(root2.join("journal.sqlite3")).unwrap();
    let req_digest: String = db
        .query_row(
            "SELECT digest FROM workspace_comments WHERE id='req2'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    db.execute(
        "INSERT INTO workspace_interpretations(id,thread,document) VALUES (?1,?2,?3)",
        rusqlite::params![
            "interp-1",
            thread2,
            json!({"source":{"session":"ac.workspace","event":"req2","snapshot":req_digest},"kind":"work","object":"task-1"}).to_string()
        ],
    )
    .unwrap();
    drop(db);
    let judge2 = Fake::new(&[("I will make the task.", Classification::Promise, 0.9)]);
    screen(root2, &judge2, "eval-interp").unwrap();
    assert!(judge2.calls.borrow().is_empty());
    let view2 = shown(root2);
    assert!(
        !view2["promise_findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["status"] == "open")
    );
}

#[test]
fn judge_failure_is_unknown_and_retains_a_bounded_pending_retry() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    register(root, "worker-a");
    let thread = main_thread(root, "req", "Please fix it.");
    comment(root, "says-a", "worker-a", &thread, "I will fix it.");
    let failing = Fake::failing();
    assert!(screen(root, &failing, "eval-error").is_err());
    let db = Connection::open(root.join("journal.sqlite3")).unwrap();
    let pending: i64 = db
        .query_row(
            "SELECT count(*) FROM workspace_promise_screenings WHERE status='pending' AND attempts=1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(pending, 1);
    drop(db);
    let judge = Fake::new(&[("I will fix it.", Classification::Promise, 0.9)]);
    screen(root, &judge, "eval-error").unwrap();
    assert_eq!(judge.calls.borrow().len(), 1);
    assert_eq!(shown(root)["promise_findings"][0]["status"], "open");
}

#[test]
fn amendments_hide_the_old_assessment_and_rescreen_the_new_text() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    register(root, "worker-a");
    let thread = main_thread(root, "req", "Please fix it.");
    comment(root, "says-a", "worker-a", &thread, "I will fix it.");
    let first = Fake::new(&[("I will fix it.", Classification::Promise, 0.9)]);
    screen(root, &first, "eval-amend").unwrap();
    assert_eq!(shown(root)["promise_findings"][0]["status"], "open");
    apply(
        root,
        "amend-a",
        "worker-a",
        json!({"operation":"amend","thread":thread,"comment":"says-a","body":"Fixed already."}),
    );
    assert!(
        !shown(root)["promise_findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["status"] == "open")
    );
    let second = Fake::new(&[("Fixed already.", Classification::NotPromise, 0.1)]);
    screen(root, &second, "eval-amend").unwrap();
    assert_eq!(
        second.calls.borrow().as_slice(),
        ["Fixed already.".to_owned()]
    );
    let view = shown(root);
    assert_eq!(
        view["promise_findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["status"] == "below_threshold")
            .count(),
        1
    );
    assert!(
        view["promise_findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["utterance_text"] == "Fixed already." && f["status"] == "below_threshold")
    );
}

#[test]
fn a_verified_conversation_pair_projects_without_a_fake_workspace_source() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    register(root, "worker-a");
    let _thread = main_thread(root, "req", "Main runs here.");
    let log = root.join("source.jsonl");
    let records = [
        json!({"type":"session_meta","payload":{"id":"source-session"}}),
        json!({"type":"response_item","timestamp":"2026-12-05T00:00:00Z","payload":{"type":"message","role":"user","id":"source-event","content":[{"type":"input_text","text":"Please fix the terminal flow."}]}}),
        json!({"type":"response_item","timestamp":"2026-12-05T00:00:01Z","payload":{"type":"message","role":"assistant","id":"assistant-event","content":[{"type":"output_text","text":"I will fix the terminal flow."}]}}),
    ];
    std::fs::write(
        &log,
        records.iter().map(|r| format!("{r}\n")).collect::<String>(),
    )
    .unwrap();
    crate::conversations::import("codex", root, &[log]).unwrap();
    let judge = Fake::new(&[(
        "I will fix the terminal flow.",
        Classification::Promise,
        0.93,
    )]);
    screen(root, &judge, "eval-conversation").unwrap();
    assert_eq!(
        judge.calls.borrow().as_slice(),
        ["I will fix the terminal flow.".to_owned()]
    );
    let view = shown(root);
    let finding = view["promise_findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["utterance_kind"] == "conversation")
        .unwrap();
    assert_eq!(finding["status"], "open");
    assert_eq!(finding["source"]["session"], "source-session");
    assert_eq!(finding["source"]["event"], "source-event");
    assert!(finding["thread"].is_null());
    assert!(finding["command"].is_null());
}

#[test]
fn a_commander_source_amendment_supersedes_and_rescreens_the_finding() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    register(root, "worker-a");
    let thread = main_thread(root, "req", "Please fix it.");
    comment(root, "says-a", "worker-a", &thread, "I will fix it.");
    let first = Fake::new(&[("I will fix it.", Classification::Promise, 0.9)]);
    screen(root, &first, "eval-source").unwrap();
    assert_eq!(shown(root)["promise_findings"][0]["status"], "open");
    apply(
        root,
        "amend-source",
        "commander",
        json!({"operation":"amend","thread":thread,"comment":"req","body":"Please fix it now."}),
    );
    assert!(
        !shown(root)["promise_findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["status"] == "open")
    );
    let second = Fake::new(&[("I will fix it.", Classification::Promise, 0.9)]);
    screen(root, &second, "eval-source").unwrap();
    assert_eq!(second.calls.borrow().len(), 1);
    let view = shown(root);
    let open: Vec<Value> = view["promise_findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["status"] == "open")
        .cloned()
        .collect();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0]["source_text"], "Please fix it now.");
}

#[test]
fn notices_and_commander_comments_are_not_screened() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    register(root, "worker-a");
    let thread = main_thread(root, "req", "Please fix it.");
    apply(
        root,
        "review-note",
        "worker-a",
        json!({
            "operation":"comment",
            "thread":thread,
            "body":"I will fix it.",
            "opinion_only":null,
            "landing_review":true,
            "request_reply":null,
            "reply_digest":null,
            "images":null,
            "image_releases":null,
            "in_reply_to":null,
            "outcome":null,
            "reason":null,
            "report":null
        }),
    );
    let judge = Fake::new(&[("I will fix it.", Classification::Promise, 0.9)]);
    screen(root, &judge, "eval-notice").unwrap();
    assert!(judge.calls.borrow().is_empty());
    assert!(
        shown(root)["promise_findings"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}
