use super::judge::Verdict;
use super::repository::snapshot_checkout;
use super::*;
use rusqlite::params;

#[test]
fn shared_reading_disappears_and_recurs_with_same_subject() {
    let root = tempfile::tempdir().unwrap();
    super::super::store::initialize(root.path()).unwrap();
    let subject = "구조 냄새 · 저장소 밖 Python 실행 · abcdef".to_string();
    let summary = "위치와 필요성을 확인하세요.".to_string();
    publish(root.path(), vec![(subject.clone(), summary.clone())], None).unwrap();
    let db = crate::storage::database(&root.path().join("journal.sqlite3")).unwrap();
    let first: String = db
        .query_row(
            "SELECT summary FROM workspace_readings WHERE source=?1 AND subject=?2",
            params![SOURCE, subject],
            |row| row.get(0),
        )
        .unwrap();
    assert!(!first.starts_with("재발"));
    assert!(
        retro_lines(&db)
            .unwrap()
            .iter()
            .any(|line| line.contains("abcdef"))
    );
    drop(db);

    publish(root.path(), Vec::new(), None).unwrap();
    let db = crate::storage::database(&root.path().join("journal.sqlite3")).unwrap();
    assert!(db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_occurrences WHERE source=?1 AND subject=?2 AND ended_at IS NOT NULL)", params![SOURCE, subject], |row| row.get::<_, bool>(0)).unwrap());
    drop(db);

    publish(root.path(), vec![(subject.clone(), summary)], None).unwrap();
    let db = crate::storage::database(&root.path().join("journal.sqlite3")).unwrap();
    let again: String = db
        .query_row(
            "SELECT summary FROM workspace_readings WHERE source=?1 AND subject=?2",
            params![SOURCE, subject],
            |row| row.get(0),
        )
        .unwrap();
    assert!(again.starts_with("재발"));
}
#[test]
fn current_repository_checks_find_long_and_comment_heavy_source() {
    let checkout = tempfile::tempdir().unwrap();
    let source = checkout.path().join("large.rs");
    let mut text = String::from("fn main() {}\n");
    text.push_str(&"// repeated investigation note\n".repeat(400));
    text.push_str(&"let value = 1;\n".repeat(101));
    std::fs::write(&source, text).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let found = snapshot_checkout(checkout.path(), "s", now);
    assert!(
        found
            .iter()
            .any(|proposal| proposal.candidate.id.ends_with(":long-file"))
    );
    assert!(
        found
            .iter()
            .any(|proposal| proposal.candidate.id.ends_with(":comments"))
    );
}

struct FixedJudge(f64);

impl judge::Judge for FixedJudge {
    fn decide(&mut self, _: &judge::Candidate) -> Result<Verdict> {
        Ok(Verdict {
            smell: true,
            confidence: self.0,
            kind: judge::Kind::Boundary,
            reason: "구체적인 근거가 작업 경계를 넘습니다.".into(),
            facts: vec![1],
        })
    }
}

#[test]
fn only_a_high_confidence_verdict_reaches_the_shared_reading() {
    let root = tempfile::tempdir().unwrap();
    let candidate = proposal(
        "test".into(),
        "boundary",
        vec!["A concrete fact.".into()],
        "구조 냄새 · 시험".into(),
        "근거".into(),
        80,
    );
    let (accepted, failure) = adjudicate_with(
        vec![candidate],
        FixedJudge(judge::THRESHOLD),
        root.path(),
        1_800_000_000,
        "fixed".into(),
    );
    assert!(failure.is_none());
    assert_eq!(accepted.len(), 1);

    let candidate = proposal(
        "low".into(),
        "boundary",
        vec!["Another concrete fact.".into()],
        "구조 냄새 · 시험 둘".into(),
        "근거".into(),
        80,
    );
    let (accepted, failure) = adjudicate_with(
        vec![candidate],
        FixedJudge(judge::THRESHOLD - 0.01),
        root.path(),
        1_800_000_001,
        "fixed".into(),
    );
    assert!(failure.is_none());
    assert!(accepted.is_empty());
}

#[test]
fn record_checks_nominate_promises_and_automated_noise_without_raw_storage() {
    let root = tempfile::tempdir().unwrap();
    super::super::store::initialize(root.path()).unwrap();
    let db = crate::storage::database(&root.path().join("journal.sqlite3")).unwrap();
    let now: i64 = db
        .query_row("SELECT unixepoch('now')", [], |row| row.get(0))
        .unwrap();
    db.execute(
        "INSERT INTO workspace_sessions(id,document) VALUES(?1,?2)",
        params!["watch-test", r#"{"id":"watch-test","engine":"watch","provider_session":"test","label":"test","registered_at":"2026-12-19T00:00:00Z"}"#],
    ).unwrap();
    db.execute(
        "INSERT INTO workspace_threads(id,target_key,target,revision,generation,session) VALUES(?1,?2,?3,1,1,NULL)",
        params!["thread", "task:thread", r#"{"kind":"task","id":"thread"}"#],
    ).unwrap();
    db.execute(
        "INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) VALUES(?1,?2,?3,?4,strftime('%Y-%m-%dT%H:%M:%fZ','now'),'{}',?5)",
        params!["promise-comment", "thread", "main", "I will repair this next hour with private-token=secret", "digest"],
    ).unwrap();
    for index in 0..6 {
        db.execute(
            "INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) VALUES(?1,?2,?3,?4,strftime('%Y-%m-%dT%H:%M:%fZ','now'),'{}',?5)",
            params![format!("notice-{index}"), "thread", "watch-test", "controller notice", format!("digest-{index}")],
        ).unwrap();
    }
    let found = records::proposed(&db, now).unwrap();
    assert!(
        found
            .iter()
            .any(|item| item.candidate.id.starts_with("record:promise:"))
    );
    assert!(
        found
            .iter()
            .any(|item| item.candidate.id.starts_with("record:noise:"))
    );
    let sent = found
        .iter()
        .flat_map(|item| item.candidate.facts.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ");
    assert!(!sent.contains("private-token=secret"));
}

#[test]
fn handlerless_button_is_only_a_candidate_and_handled_controls_are_ignored() {
    let checkout = tempfile::tempdir().unwrap();
    let source = checkout.path().join("Board.svelte");
    std::fs::write(
        &source,
        "<button class=\"primary\">Save</button>\n<button on:click={save}>Cancel</button>\n",
    )
    .unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let found = snapshot_checkout(checkout.path(), "s", now);
    let buttons = found
        .iter()
        .filter(|item| item.candidate.id.ends_with(":button"))
        .collect::<Vec<_>>();
    assert_eq!(buttons.len(), 1);
    assert!(buttons[0].summary.contains("Save"));
    assert!(!buttons[0].summary.contains("Cancel"));
}

#[test]
fn normalized_hook_activity_reaches_the_candidate_collector() {
    let checkout = tempfile::tempdir().unwrap();
    std::fs::write(checkout.path().join("large.rs"), "line\n".repeat(501)).unwrap();
    let root = tempfile::tempdir().unwrap();
    super::super::store::initialize(root.path()).unwrap();
    let activity = Connection::open(root.path().join("activity.sqlite3")).unwrap();
    activity.execute_batch(
        "CREATE TABLE activity_event(id INTEGER PRIMARY KEY,session TEXT,provider TEXT,checkout TEXT,at INTEGER,tool TEXT,kind TEXT,executable TEXT,language TEXT,subject TEXT,inside INTEGER,fingerprint TEXT,event_hash TEXT);",
    ).unwrap();
    let now: i64 = activity
        .query_row("SELECT unixepoch('now')", [], |row| row.get(0))
        .unwrap();
    activity.execute(
        "INSERT INTO activity_event(session,provider,checkout,at,tool,kind,executable,language,subject,inside,fingerprint,event_hash) VALUES('s','p',?1,?2,'Write','file',NULL,'Rust','large.rs',1,'fp','event')",
        params![checkout.path().to_string_lossy(), now],
    ).unwrap();
    let workspace = crate::storage::read_database(&root.path().join("journal.sqlite3")).unwrap();
    let found = proposed(&activity, &workspace, now).unwrap();
    assert!(
        found
            .iter()
            .any(|item| item.candidate.id.starts_with("activity:long-file:"))
    );
}
