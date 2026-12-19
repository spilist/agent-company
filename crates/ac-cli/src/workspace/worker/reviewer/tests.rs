use super::check::{Args, now_ms};
use super::prepare::add_argv;
use super::record::{
    Tokens, marker, merge_entries, parse_marker, recovered_marker, render_success,
};
use super::*;
use crate::storage::digest;
use ac_agents::account::Binding;
use std::path::Path;
use std::process::Command;

fn sample() -> RunRecord {
    RunRecord {
        id: "reviewer-test".into(),
        thread: "ws-task".into(),
        at: 10,
        comment: None,
        agent: Some("codex".into()),
        profile: Some("opengateway".into()),
        provider: Some("opengateway".into()),
        account: Some("codex:abc".into()),
        model: Some("deepseek/eco".into()),
        session: Some("thread-1".into()),
        path: Some("/tree".into()),
        commit: Some("a".repeat(40)),
        subject: Some("commit:".to_owned() + &"a".repeat(40)),
        prompt_sha256: Some("b".repeat(64)),
        critique_skill_sha256: Some("c".repeat(64)),
        duration_ms: Some(12),
        exit: Some(0),
        status: "succeeded".into(),
        reason: None,
        tokens: Tokens {
            input: Some(10),
            read: Some(2),
            write: Some(1),
            output: Some(5),
        },
        result_sha256: None,
        result_bytes: None,
        result_parts: None,
        posted_by: None,
        verified: false,
    }
}

#[test]
fn marker_roundtrip_and_success_chunks_are_exact() {
    let mut result = String::from("가는");
    result.push_str(&"가나다라마 바사아자차".repeat(9000));
    let record = sample();
    let (ready, bodies) = render_success(&record, &result).unwrap();
    assert!(bodies.len() > 1, "long result must be chunked");
    assert!(bodies.iter().all(|body| body.len() <= record::MAX_COMMENT));
    assert_eq!(ready.result_parts, Some(bodies.len() as u64));
    assert_eq!(
        ready.result_sha256.as_deref(),
        Some(digest(result.as_bytes()).as_str())
    );
    let parsed = parse_marker(&bodies[0]).unwrap();
    assert_eq!(parsed.id, "reviewer-test");
    assert_eq!(parsed.session.as_deref(), Some("thread-1"));
    assert!(!parsed.verified);
    let split = bodies[0].split_once("\n\n").unwrap().1.to_owned();
    let mut rebuilt = split;
    for body in &bodies[1..] {
        let (_, chunk) = body.split_once('\n').unwrap();
        rebuilt.push_str(chunk);
    }
    assert_eq!(rebuilt, result);
    let text = marker(&parsed);
    assert!(text.starts_with(record::PREFIX) && text.ends_with(record::SUFFIX));
}

#[test]
fn cli_output_parsers_fail_closed_and_extract_required_fields() {
    let codex = concat!(
        "{\"type\":\"thread.started\",\"thread_id\":\"t-1\",\"model\":\"gpt-x\"}\n",
        "{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"hello\"}}\n",
        "{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":10,\"cached_input_tokens\":3,\"output_tokens\":4}}\n"
    );
    let parsed = output::parse("codex", codex.as_bytes(), None, None).unwrap();
    assert_eq!(parsed.session, "t-1");
    assert_eq!(parsed.model, "gpt-x");
    assert_eq!(parsed.result, "hello");
    assert_eq!(
        parsed.tokens,
        Tokens {
            input: Some(10),
            read: Some(3),
            write: Some(0),
            output: Some(4)
        }
    );
    assert!(output::parse("codex", b"{\"type\":\"turn.completed\"}", None, None).is_err());
    assert!(output::parse("codex", b"not json", None, None).is_err());
    assert!(output::parse("codex", concat!(
        "{\"type\":\"thread.started\",\"thread_id\":\"t\"}\n",
        "{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":1,\"cached_input_tokens\":0,\"output_tokens\":1}}\n",
        "{\"type\":\"error\",\"message\":\"boom\"}\n"
    ).as_bytes(), None, None).is_err());

    let opencode = concat!(
        "{\"type\":\"step_start\",\"sessionID\":\"ses_1\"}\n",
        "{\"type\":\"text\",\"part\":{\"type\":\"text\",\"text\":\"OK\"}}\n",
        "{\"type\":\"step_finish\",\"part\":{\"type\":\"step-finish\",\"reason\":\"stop\",\"tokens\":{\"input\":5,\"output\":2,\"cache\":{\"read\":1,\"write\":0}}}}\n"
    );
    let parsed =
        output::parse("opencode", opencode.as_bytes(), None, Some("opencode-go/m")).unwrap();
    assert_eq!(parsed.session, "ses_1");
    assert_eq!(parsed.model, "opencode-go/m");
    assert_eq!(parsed.result, "OK");
    assert_eq!(
        parsed.tokens,
        Tokens {
            input: Some(5),
            read: Some(1),
            write: Some(0),
            output: Some(2)
        }
    );
    assert!(
        output::parse(
            "opencode",
            b"{\"type\":\"error\",\"error\":{\"message\":\"limit\"}}",
            None,
            Some("m")
        )
        .is_err()
    );
    assert!(
        output::parse(
            "opencode",
            "{\"type\":\"text\",\"sessionID\":\"s\",\"part\":{\"text\":\"x\"}}\n".as_bytes(),
            None,
            Some("m")
        )
        .is_err()
    );

    let claude = r#"{"result":"done","session_id":"c-1","model":"claude-x","usage":{"input_tokens":5,"cache_read_input_tokens":1,"cache_creation_input_tokens":2,"output_tokens":3}}"#;
    let parsed = output::parse("claude", claude.as_bytes(), None, None).unwrap();
    assert_eq!(parsed.session, "c-1");
    assert_eq!(parsed.model, "claude-x");
    assert_eq!(parsed.result, "done");
    assert_eq!(
        parsed.tokens,
        Tokens {
            input: Some(5),
            read: Some(1),
            write: Some(2),
            output: Some(3)
        }
    );
    assert!(
        output::parse(
            "claude",
            br#"{"result":"x","session_id":"s","is_error":true}"#,
            None,
            None
        )
        .is_err()
    );
    let missing = r#"{"result":"done","session_id":"c-1","usage":{"input_tokens":5}}"#;
    assert!(output::parse("claude", missing.as_bytes(), None, None).is_err());
}

#[test]
fn cli_argv_keeps_read_only_and_hook_isolation() {
    let binding = |agent: &str, db: bool| -> Binding {
        serde_json::from_value(serde_json::json!({
            "agent": agent, "account": format!("{agent}:x"), "home": "/tmp/home",
            "config": null, "executable": "/bin/true", "path": "/bin",
            "opencode_db": db
        }))
        .unwrap()
    };
    let mut codex = Command::new("codex");
    add_argv(
        &mut codex,
        "codex",
        &binding("codex", false),
        &Some("opengateway".into()),
        &Some("m".into()),
        Path::new("/tmp/t"),
        Path::new("/tmp/last"),
        "Read the file /tmp/t/prompt.md and do what it says.",
    )
    .unwrap();
    let args: Vec<_> = codex
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert!(args.windows(2).any(|w| w == ["--sandbox", "read-only"]));
    assert!(args.windows(2).any(|w| w == ["--profile", "opengateway"]));
    assert!(args.windows(2).any(|w| w == ["--model", "m"]));
    assert!(
        args.windows(2)
            .any(|w| w == ["--output-last-message", "/tmp/last"])
    );

    let mut claude = Command::new("claude");
    add_argv(
        &mut claude,
        "claude",
        &binding("claude", false),
        &None,
        &Some("sonnet".into()),
        Path::new("/tmp/t"),
        Path::new("/tmp/last"),
        "instruction",
    )
    .unwrap();
    let args: Vec<_> = claude
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert!(args.windows(2).any(|w| w == ["--tools", "Read,Grep,Glob"]));
    assert!(!args.iter().any(|a| a == "Bash" || a.contains("Bash")));
    assert!(
        args.windows(2)
            .any(|w| w == ["--disallowedTools", "Edit,Write,NotebookEdit"])
    );
    assert!(
        args.windows(2)
            .any(|w| w == ["--strict-mcp-config", "--mcp-config"])
    );
    assert!(args.windows(2).any(|w| w == ["--setting-sources", ""]));
    assert!(args.iter().any(|a| a.contains("disableAllHooks")));
    assert!(args.windows(2).any(|w| w == ["--add-dir", "/tmp/t"]));

    let mut opencode = Command::new("opencode");
    add_argv(
        &mut opencode,
        "opencode",
        &binding("opencode", true),
        &None,
        &Some("opencode-go/m".into()),
        Path::new("/tmp/t"),
        Path::new("/tmp/last"),
        "instruction",
    )
    .unwrap();
    let args: Vec<_> = opencode
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert!(args.starts_with(&[
        "run".to_owned(),
        "--auto".to_owned(),
        "--format".to_owned(),
        "json".to_owned(),
        "--agent".to_owned(),
        "plan".to_owned(),
        "--standalone".to_owned()
    ]));
    assert!(args.windows(2).any(|w| w == ["--model", "opencode-go/m"]));
}

#[test]
fn ledger_keeps_state_and_reconciles_stale_started_rows() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut record = sample();
    record.status = "started".into();
    record.result_sha256 = None;
    record.result_bytes = None;
    record.result_parts = None;
    let future = now_ms() + 100_000;
    assert!(ledger::insert_started(root, &record, future).unwrap());
    let mut rival = record.clone();
    rival.thread = "other-thread".into();
    assert!(
        !ledger::insert_started(root, &rival, future).unwrap(),
        "the id is claimed once"
    );
    assert_eq!(
        ledger::get(root, &record.id)
            .unwrap()
            .unwrap()
            .record
            .thread,
        record.thread
    );
    let stored = ledger::get(root, &record.id).unwrap().unwrap();
    assert_eq!(stored.record.status, "started");
    ledger::reconcile_stale(root, future + 1).unwrap();
    let stored = ledger::get(root, &record.id).unwrap().unwrap();
    assert_eq!(stored.record.status, "failed");
    assert!(stored.record.reason.unwrap().contains("중단"));
    record.status = "succeeded".into();
    record.comment = Some("reviewer-test".into());
    record.result_sha256 = Some(digest(b"ok"));
    record.result_bytes = Some(2);
    record.result_parts = Some(1);
    record.verified = true;
    ledger::save(root, &record, Some("ok"), 1, 1, future).unwrap();
    let stored = ledger::get(root, &record.id).unwrap().unwrap();
    assert_eq!(stored.record.status, "succeeded");
    assert_eq!(stored.result.as_deref(), Some("ok"));
    assert_eq!(stored.posted, 1);
    let listed = ledger::list(root);
    assert_eq!(listed.len(), 1);
    assert!(listed[0].verified);
    assert!(!ledger::tag(root).is_empty());
    let mut posting = record.clone();
    posting.id = "reviewer-posting".into();
    posting.status = "posting".into();
    posting.comment = None;
    ledger::save(root, &posting, Some("ok"), 2, 1, 1).unwrap();
    let stale = ledger::get(root, "reviewer-posting").unwrap().unwrap();
    assert_eq!(stale.record.status, "failed");
    assert!(stale.record.reason.unwrap().contains("게시 완료"));
    let listed = ledger::list(root);
    let row = listed.iter().find(|r| r.id == "reviewer-posting").unwrap();
    assert_eq!(row.status, "failed");
    assert!(row.reason.as_deref().unwrap().contains("게시 완료"));
    let db = rusqlite::Connection::open(root.join("worker-reviewers.sqlite")).unwrap();
    db.execute(
        "UPDATE runs SET result='tampered' WHERE id=?1",
        [&record.id],
    )
    .unwrap();
    let tampered = ledger::get(root, &record.id).unwrap().unwrap();
    assert!(tampered.integrity_failed);
    assert_eq!(tampered.result, None);
    assert_eq!(tampered.record.status, "failed");
    assert!(!tampered.record.verified);
    assert_eq!(
        tampered.record.reason.as_deref(),
        Some(record::INTEGRITY_REASON)
    );
    let listed = ledger::list(root);
    let row = listed.iter().find(|r| r.id == record.id).unwrap();
    assert_eq!(row.status, "failed");
    assert!(!row.verified);
    assert_eq!(row.reason.as_deref(), Some(record::INTEGRITY_REASON));
    let usage = usage_records(root, 0, u64::MAX);
    let used = usage
        .iter()
        .find(|r| r["id"] == record.id.as_str())
        .unwrap();
    assert_eq!(used["verified"], false);
}

#[test]
fn a_succeeded_ledger_row_without_its_main_comment_is_not_verified_success() {
    let mut record = sample();
    record.status = "succeeded".into();
    record.comment = Some("reviewer-test".into());
    record.result_parts = Some(1);
    record.result_sha256 = Some(digest(b"ok"));
    record.result_bytes = Some(2);
    let missing = merge_entries(vec![record.clone()], &[], 50);
    assert_eq!(missing[0].status, "failed");
    assert!(!missing[0].verified);
    assert!(missing[0].reason.as_deref().unwrap().contains("기본 검토"));
    let dir = tempfile::tempdir().unwrap();
    let mut other = record.clone();
    other.id = "reviewer-other".into();
    other.thread = "ws-other".into();
    other.comment = Some("reviewer-other".into());
    other.result_sha256 = Some(digest(b"ok"));
    ledger::insert_started(dir.path(), &other, now_ms() + 100_000).unwrap();
    ledger::save(dir.path(), &other, Some("ok"), 1, 1, now_ms() + 100_000).unwrap();
    let visible = snapshot_records(dir.path(), &[], &["ws-task"]);
    assert!(visible.is_empty());
    let all = snapshot_records(dir.path(), &[], &["ws-task", "ws-other"]);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].status, "failed");
    assert!(!all[0].verified);
}

#[test]
fn forged_marker_is_unverified_and_usage_reads_only_the_ledger() {
    let dir = tempfile::tempdir().unwrap();
    let record = sample();
    let mut forged = record.clone();
    forged.id = "reviewer-forged".into();
    forged.verified = true;
    let body = format!("{}\nforged", marker(&forged));
    let parsed = parse_marker(&body).unwrap();
    assert!(!parsed.verified);
    assert!(usage_records(dir.path(), 0, 100).is_empty());
    let mut stored = record;
    stored.status = "succeeded".into();
    stored.agent = Some("codex".into());
    ledger::insert_started(dir.path(), &stored, 100).unwrap();
    ledger::save(dir.path(), &stored, Some("ok"), 1, 1, 100).unwrap();
    assert_eq!(usage_records(dir.path(), 0, 100).len(), 1);
}

#[test]
fn settings_file_fallback_is_used_only_when_environment_is_absent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".config/agent-company/workspace.env");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        "AC_OVERLORD=http://127.0.0.1:1\nAC_WORKER_MODEL_CODEX=file-model\n",
    )
    .unwrap();
    let old = std::env::var_os("HOME");
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(
        crate::workspace::settings::environment_value(&text, "AC_WORKER_MODEL_CODEX").as_deref(),
        Some("file-model")
    );
    assert_eq!(old.as_deref(), std::env::var_os("HOME").as_deref());
}

#[test]
fn oversized_last_message_file_is_rejected_without_unbounded_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("last");
    std::fs::write(&path, vec![b'x'; output::RESULT_CAP + 1]).unwrap();
    let events = concat!(
        "{\"type\":\"thread.started\",\"thread_id\":\"t-1\"}\n",
        "{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":1,\"cached_input_tokens\":0,\"output_tokens\":1}}\n"
    );
    let error = output::parse("codex", events.as_bytes(), Some(&path), None).unwrap_err();
    assert!(error.contains("1MiB"), "{error}");
}

#[test]
fn one_resume_claim_owns_recovery_and_renews_the_deadline() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut record = sample();
    record.status = "failed".into();
    record.reason = Some("old failure".into());
    record.result_parts = Some(2);
    record.result_sha256 = Some(digest(b"ok"));
    record.result_bytes = Some(2);
    let base = now_ms() + 10_000;
    ledger::save(root, &record, Some("ok"), 2, 1, base + 100).unwrap();
    let stored = ledger::get(root, &record.id).unwrap().unwrap();
    assert!(ledger::claim_resume(root, &stored, base + 500).unwrap());
    assert!(
        !ledger::claim_resume(root, &stored, base + 600).unwrap(),
        "a second caller with the same observed row must not own recovery"
    );
    let claimed = ledger::get(root, &record.id).unwrap().unwrap();
    assert_eq!(claimed.record.status, "posting");
    assert_eq!(claimed.deadline, base + 500);
    assert!(claimed.updated_at > stored.updated_at);
    let mut succeeded = record.clone();
    succeeded.status = "succeeded".into();
    succeeded.comment = Some(record.id.clone());
    succeeded.verified = true;
    ledger::save(root, &succeeded, Some("ok"), 2, 2, base + 500).unwrap();
    assert!(
        !ledger::claim_resume(root, &stored, base + 900).unwrap(),
        "a delayed retry cannot overwrite the finished recovery"
    );
    let after = ledger::get(root, &record.id).unwrap().unwrap();
    assert_eq!(after.record.status, "succeeded");
    assert_eq!(after.posted, 2);
}

#[test]
fn comment_only_reviewer_merge_shows_failure_and_recovers_only_with_intact_parts() {
    let data = "가".repeat(20000);
    let mut record = sample();
    record.id = "reviewer-x".into();
    let (ready, bodies) = render_success(&record, &data).unwrap();
    assert!(bodies.len() >= 2);
    let success_body = bodies[0].clone();
    let part2 = bodies[1].clone();
    let mut failed = ready.clone();
    failed.status = "failed".into();
    failed.reason = Some("second failed".into());
    let failure_body = super::record::failure_body(&failed, "");
    let recovered_body = format!("{}\nrecovered", recovered_marker(&ready));
    let complete = [
        ("reviewer-x", "ws-task", "worker-a", success_body.as_str()),
        (
            "reviewer-x-fail-1-1",
            "ws-task",
            "worker-a",
            failure_body.as_str(),
        ),
        ("reviewer-x-p2", "ws-task", "worker-a", part2.as_str()),
    ];
    let merged = merge_entries(vec![], &complete, 50);
    assert_eq!(merged.len(), 1);
    assert_eq!(
        merged[0].status, "failed",
        "an intact success body must not clear a later failure without a recovery observation"
    );
    assert!(!merged[0].verified);
    let reversed = [
        (
            "reviewer-x-fail-0-1",
            "ws-task",
            "worker-a",
            failure_body.as_str(),
        ),
        ("reviewer-x", "ws-task", "worker-a", success_body.as_str()),
        ("reviewer-x-p2", "ws-task", "worker-a", part2.as_str()),
    ];
    let merged = merge_entries(vec![], &reversed, 50);
    assert_eq!(
        merged[0].status, "failed",
        "a first result posted after a failure is not a recovery confirmation"
    );
    let recovery_after_failure = [
        (
            "reviewer-x-fail-0-1",
            "ws-task",
            "worker-a",
            failure_body.as_str(),
        ),
        ("reviewer-x", "ws-task", "worker-a", success_body.as_str()),
        ("reviewer-x-p2", "ws-task", "worker-a", part2.as_str()),
        (
            "reviewer-x-recovered-1",
            "ws-task",
            "worker-a",
            recovered_body.as_str(),
        ),
    ];
    let merged = merge_entries(vec![], &recovery_after_failure, 50);
    assert_eq!(merged[0].status, "succeeded");
    let recovered = [
        ("reviewer-x", "ws-task", "worker-a", success_body.as_str()),
        (
            "reviewer-x-fail-1-1",
            "ws-task",
            "worker-a",
            failure_body.as_str(),
        ),
        ("reviewer-x-p2", "ws-task", "worker-a", part2.as_str()),
        (
            "reviewer-x-recovered-1",
            "ws-task",
            "worker-a",
            recovered_body.as_str(),
        ),
    ];
    let merged = merge_entries(vec![], &recovered, 50);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].status, "succeeded");
    assert!(!merged[0].verified);
    assert_eq!(merged[0].comment.as_deref(), Some("reviewer-x"));
    let failed_again = [
        ("reviewer-x", "ws-task", "worker-a", success_body.as_str()),
        (
            "reviewer-x-recovered-1",
            "ws-task",
            "worker-a",
            recovered_body.as_str(),
        ),
        (
            "reviewer-x-fail-replay-2",
            "ws-task",
            "worker-a",
            failure_body.as_str(),
        ),
    ];
    let merged = merge_entries(vec![], &failed_again, 50);
    assert_eq!(
        merged[0].status, "failed",
        "a failure posted after recovery must win by sequence"
    );
    let tampered = part2.replacen("가", "나", 1);
    let wrong = [
        ("reviewer-x", "ws-task", "worker-a", success_body.as_str()),
        (
            "reviewer-x-fail-1-1",
            "ws-task",
            "worker-a",
            failure_body.as_str(),
        ),
        ("reviewer-x-p2", "ws-task", "worker-a", tampered.as_str()),
        (
            "reviewer-x-recovered-1",
            "ws-task",
            "worker-a",
            recovered_body.as_str(),
        ),
    ];
    let merged = merge_entries(vec![], &wrong, 50);
    assert_eq!(merged[0].status, "failed");
    let bad_header = part2.replacen("2/2", "9/9", 1);
    let header = [
        ("reviewer-x", "ws-task", "worker-a", success_body.as_str()),
        (
            "reviewer-x-fail-1-1",
            "ws-task",
            "worker-a",
            failure_body.as_str(),
        ),
        ("reviewer-x-p2", "ws-task", "worker-a", bad_header.as_str()),
        (
            "reviewer-x-recovered-1",
            "ws-task",
            "worker-a",
            recovered_body.as_str(),
        ),
    ];
    let merged = merge_entries(vec![], &header, 50);
    assert_eq!(
        merged[0].status, "failed",
        "a mismatched part header must not clear the failure"
    );
}

#[test]
fn releasing_an_unconfirmed_resume_claim_leaves_a_retryable_row() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut record = sample();
    record.status = "posting".into();
    record.result_parts = Some(1);
    record.result_sha256 = Some(digest(b"ok"));
    record.result_bytes = Some(2);
    ledger::save(root, &record, Some("ok"), 1, 0, 50).unwrap();
    let stored = ledger::get(root, &record.id).unwrap().unwrap();
    let args = Args {
        store: root.to_path_buf(),
        endpoint: "http://127.0.0.1:1".into(),
        key: Path::new("/tmp/unused-reviewer-key").to_path_buf(),
        thread: "ws-task".into(),
        prompt: Path::new("/tmp/unused-reviewer-prompt").to_path_buf(),
        agent: None,
        tree: Path::new("/tmp").to_path_buf(),
        seconds: 900,
        id: Some(record.id.clone()),
        subject: record.subject.clone().unwrap_or_default(),
    };
    let error = super::release_unconfirmed(
        &args,
        &stored.record,
        "ok",
        1,
        0,
        stored.deadline,
        "읽지 못해 확인하지 못함".into(),
    )
    .unwrap_err();
    assert!(error.to_string().contains("확인하지 못함"));
    let after = ledger::get(root, &record.id).unwrap().unwrap();
    assert_eq!(after.record.status, "failed");
    assert_eq!(after.result.as_deref(), Some("ok"));
    assert_eq!(after.posted, 0);
    assert!(ledger::claim_resume(root, &after, now_ms() + 10_000).unwrap());
}
