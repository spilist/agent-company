use super::*;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

#[path = "decisions_mock_tests.rs"]
mod mock;
use mock::MockDecisions;

const LATER: &str = "9999-01-01T00:00:00.000Z";

fn switch(w: &Workspace, word: &str) {
    fs::write(w.directory.path().join(ac_cli::decisions::SWITCH), word).unwrap();
}

fn claude_transcript(w: &Workspace, name: &str, messages: &[(&str, &str)]) -> PathBuf {
    let path = w.directory.path().join(name);
    let mut lines = vec![json!({
        "type":"user","uuid":"u0","parentUuid":null,"isSidechain":false,"timestamp":LATER,
        "origin":{"kind":"human"},"promptSource":"typed",
        "message":{"content":[{"type":"text","text":"work"}]}
    })];
    let mut parent = "u0".to_owned();
    for (index, (role, text)) in messages.iter().enumerate() {
        let id = format!("m{index}");
        if *role == "user" {
            lines.push(json!({
                "type":"user","uuid":id,"parentUuid":parent,"isSidechain":false,"timestamp":LATER,
                "origin":{"kind":"human"},"promptSource":"typed",
                "message":{"content":[{"type":"text","text":text}]}
            }));
        } else {
            lines.push(json!({
                "type":"assistant","uuid":id,"parentUuid":parent,"isSidechain":false,"timestamp":LATER,
                "message":{"content":[{"type":"text","text":text}]}
            }));
        }
        parent = id;
    }
    fs::write(
        &path,
        lines
            .iter()
            .map(|line| format!("{line}\n"))
            .collect::<String>(),
    )
    .unwrap();
    path
}

fn stop(w: &Workspace, transcript: &std::path::Path, engine: &str) -> Value {
    let output = super::said(super::hook_for(
        w,
        "Stop",
        json!({"transcript_path": transcript, "stop_hook_active": false}),
        &w.directory.path().join("run"),
        engine,
    ));
    if output.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(&output).unwrap()
    }
}

fn import_vault(w: &Workspace, destination: &str, document: &str) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
        .env("HOME", w.directory.path())
        .args(["vault", "import", "ac", destination])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(document.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn basis(w: &Workspace, thread: &str) -> Value {
    w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == thread)
        .unwrap()["basis"]
        .clone()
}

fn question(
    w: &Workspace,
    key: &str,
    thread: &str,
    body: &str,
    options: Value,
    steps: Option<Vec<&str>>,
    supersedes: Option<&str>,
) -> Value {
    let mut command = json!({
        "operation":"question","thread":thread,"basis":basis(w,thread),"body":body,"options":options,
        "respondent":"commander","affects":[],"supersedes":supersedes
    });
    if let Some(steps) = steps {
        command["steps"] = json!(steps);
    }
    w.apply(key, "worker-a", command)["result"].clone()
}

fn setup(engine: &str) -> (Workspace, String, MockDecisions) {
    let (mut w, _stand, thread) = super::begun(engine, vec![]);
    super::bind_main(&w);
    w.apply(
        "setup-reply",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"Handled for the fixture."}),
    );
    import_vault(&w, "decisions", "OPENAI_API_KEY=test-secret-key\n");
    switch(&w, "on");
    let mock = MockDecisions::start();
    fs::write(w.directory.path().join("decisions-url"), &mock.url).unwrap();
    w.stop();
    w.start();
    (w, thread, mock)
}

#[test]
fn main_stop_hook_uses_decisions_api_and_blocks_until_steps_and_done_option_are_open() {
    let (w, thread, mock) = setup("claude");
    let transcript = claude_transcript(
        &w,
        "claude-turn.jsonl",
        &[("assistant", "Tailscale 접근 규칙에 한 줄을 추가해 주세요.")],
    );
    mock.push(0.9);
    let blocked = stop(&w, &transcript, "claude");
    assert_eq!(blocked["decision"], "block", "{blocked}");
    let reason = blocked["reason"].as_str().unwrap();
    assert!(reason.contains("ac workspace ask"), "{reason}");
    assert!(reason.contains(&thread), "{reason}");
    assert!(reason.contains("--alongside"), "{reason}");
    let seen = mock.requests();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].authorization, "bearer test-secret-key");
    assert!(!seen[0].body.to_string().contains("test-secret-key"));
    assert_eq!(seen[0].body["model"], "gpt-6-luna");
    assert_eq!(seen[0].body["questions"][0]["type"], "predicate");
    assert!(
        seen[0].body["questions"][0]["instructions"]
            .as_str()
            .unwrap()
            .contains("했다")
    );

    let no_steps = question(
        &w,
        "no-steps",
        &thread,
        "Tailscale 접근 규칙에 한 줄을 추가해 주세요.",
        json!(["했다", "나중에"]),
        None,
        None,
    );
    mock.push(0.9);
    assert!(
        stop(&w, &transcript, "claude")["decision"] == "block",
        "steps are required"
    );
    let no_done = question(
        &w,
        "no-done",
        &thread,
        "Tailscale 접근 규칙에 한 줄을 추가해 주세요.",
        json!(["예", "아니오"]),
        Some(vec!["Tailscale 콘솔에 한 줄 추가"]),
        Some(no_steps["id"].as_str().unwrap()),
    );
    mock.push(0.9);
    assert!(
        stop(&w, &transcript, "claude")["decision"] == "block",
        "했다 option is required"
    );
    let opened = question(
        &w,
        "done",
        &thread,
        "Tailscale 접근 규칙에 한 줄을 추가해 주세요.",
        json!(["했다", "나중에"]),
        Some(vec!["Tailscale 콘솔에 tag:grokbot 한 줄 추가"]),
        Some(no_done["id"].as_str().unwrap()),
    );
    assert_eq!(
        opened["steps"],
        json!(["Tailscale 콘솔에 tag:grokbot 한 줄 추가"])
    );
    mock.push(0.1);
    assert!(
        stop(&w, &transcript, "claude").get("decision").is_none(),
        "matching steps and 했다 pass"
    );
    mock.push(0.9);
    assert_eq!(
        stop(&w, &transcript, "claude")["decision"],
        "block",
        "a positive judge on a complete board still blocks"
    );
    let seen = mock.requests();
    assert!(
        seen.last().unwrap().body["input"]
            .as_str()
            .unwrap()
            .contains("OPEN COMMANDER QUESTIONS ON BOARD")
    );

    let two = claude_transcript(
        &w,
        "multi.jsonl",
        &[(
            "assistant",
            "Tailscale 접근 규칙에 한 줄을 추가해 주세요.\nGrok Bot도 등록해 주세요.",
        )],
    );
    mock.push(0.9);
    let multi = stop(&w, &two, "claude");
    assert_eq!(
        multi["decision"], "block",
        "second unasked action must block"
    );
    assert!(
        multi["reason"].as_str().unwrap().contains("Grok Bot"),
        "{multi}"
    );

    let negative = claude_transcript(
        &w,
        "negative.jsonl",
        &[("assistant", "검토 pass와 설치 결정을 기록했습니다.")],
    );
    mock.push(0.0);
    assert!(stop(&w, &negative, "claude").get("decision").is_none());

    let earlier = claude_transcript(
        &w,
        "earlier.jsonl",
        &[
            ("assistant", "Tailscale 접근 규칙에 한 줄을 추가해 주세요."),
            ("assistant", "끝나면 알려 주세요."),
        ],
    );
    mock.push(0.9);
    assert_eq!(stop(&w, &earlier, "claude")["decision"], "block");
}

#[test]
fn decision_threshold_and_choice_rule_work() {
    let (w, thread, mock) = setup("claude");
    let transcript = claude_transcript(
        &w,
        "choice.jsonl",
        &[("assistant", "peer-b Codex를 opengateway로 바꿀까요?")],
    );
    mock.push(0.24);
    let low = stop(&w, &transcript, "claude");
    assert!(
        low.get("decision").is_none(),
        "{low} reqs={:?}",
        mock.requests().len()
    );
    mock.push(0.25);
    assert_eq!(stop(&w, &transcript, "claude")["decision"], "block");
    let one = question(
        &w,
        "one",
        &thread,
        "peer-b Codex를 opengateway로 바꿀까요?",
        json!(["전환"]),
        None,
        None,
    );
    mock.push(0.9);
    assert_eq!(stop(&w, &transcript, "claude")["decision"], "block");
    question(
        &w,
        "two",
        &thread,
        "peer-b Codex를 opengateway로 바꿀까요?",
        json!(["유지", "전환"]),
        None,
        Some(one["id"].as_str().unwrap()),
    );
    mock.push(0.1);
    assert!(stop(&w, &transcript, "claude").get("decision").is_none());
}

#[test]
fn a_failing_decisions_service_still_runs_the_local_structural_check() {
    let (w, thread, mock) = setup("claude");
    let transcript = claude_transcript(
        &w,
        "outage.jsonl",
        &[("assistant", "Tailscale 접근 규칙에 한 줄을 추가해 주세요.")],
    );
    question(
        &w,
        "outage-no-steps",
        &thread,
        "Tailscale 접근 규칙에 한 줄을 추가해 주세요.",
        json!(["했다", "나중에"]),
        None,
        None,
    );
    mock.fail_next(1);
    let blocked = stop(&w, &transcript, "claude");
    assert_eq!(mock.requests().len(), 1, "the failing request was made");
    assert_eq!(
        blocked["decision"], "block",
        "outage must not open the check: {blocked}"
    );
}

#[test]
fn an_empty_board_and_a_failing_decisions_service_still_block_an_uncovered_action() {
    let (w, thread, mock) = setup("claude");
    let transcript = claude_transcript(
        &w,
        "empty-board.jsonl",
        &[("assistant", "Tailscale 접근 규칙에 한 줄을 추가해 주세요.")],
    );
    mock.fail_next(1);
    let blocked = stop(&w, &transcript, "claude");
    assert_eq!(blocked["decision"], "block", "{blocked}");
    assert!(blocked["reason"].as_str().unwrap().contains(&thread));
}

#[path = "commander_action_repair.rs"]
mod repair;

#[path = "commander_action_replay.rs"]
mod replay;

#[path = "commander_action_mcp.rs"]
mod mcp_ask;

#[path = "commander_action_successor.rs"]
mod successor;

#[path = "commander_action_mixed.rs"]
mod mixed;

#[path = "commander_action_destination.rs"]
mod destination;

#[test]
fn a_vault_value_cut_in_half_by_truncation_is_never_sent() {
    let (w, thread, mock) = setup("claude");
    let cue = "\nTailscale 접근 규칙에 한 줄을 추가해 주세요.";
    let turn = format!(
        "{}\ntest-secret-key{}{cue}",
        "x".repeat(5_000),
        "y".repeat(16_000 - 8 - cue.len())
    );
    let transcript = claude_transcript(&w, "cut.jsonl", &[("assistant", &turn)]);
    question(
        &w,
        "cut-no-steps",
        &thread,
        "Tailscale 접근 규칙에 한 줄을 추가해 주세요.",
        json!(["했다", "나중에"]),
        None,
        None,
    );
    mock.push(0.9);
    let blocked = stop(&w, &transcript, "claude");
    assert!(
        mock.requests().is_empty(),
        "no part of a vault value may leave the host"
    );
    assert_eq!(blocked["decision"], "block", "{blocked}");
}

#[test]
fn uncovered_action_stays_blocked_but_transcript_errors_warn() {
    let (w, _thread, mock) = setup("claude");
    let count = claude_transcript(
        &w,
        "count.jsonl",
        &[("assistant", "Tailscale 접근 규칙에 한 줄을 추가해 주세요.")],
    );
    mock.push(0.9);
    assert_eq!(stop(&w, &count, "claude")["decision"], "block");
    mock.push(0.9);
    let retry = stop(&w, &count, "claude");
    assert_eq!(retry["decision"], "block", "{retry}");
    assert!(retry["reason"].as_str().unwrap().contains("Tailscale"));
    assert_eq!(
        mock.requests().len(),
        1,
        "the same text is not judged again"
    );
    let dir = w.directory.path().join("not-a-transcript");
    fs::create_dir(&dir).unwrap();
    let error = stop(&w, &dir, "claude");
    assert!(error.get("decision").is_none(), "{error}");
    assert!(
        error["systemMessage"]
            .as_str()
            .is_some_and(|message| message.contains("Commander action check skipped")),
        "{error}"
    );
}

#[test]
fn codex_rollout_is_located_and_checked_with_the_same_rule() {
    let (w, thread, mock) = setup("codex");
    let codex_home = w.directory.path().join(".codex");
    fs::create_dir_all(&codex_home).unwrap();
    let rollout = codex_home.join("rollout.jsonl");
    let records = [
        json!({"type":"session_meta","payload":{"id":"thread-worker-a"}}),
        json!({"type":"response_item","timestamp":LATER,"payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"work"}]}}),
        json!({"type":"response_item","timestamp":LATER,"payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Grok Bot을 등록해 주세요."}]}}),
    ];
    fs::write(
        &rollout,
        records.iter().map(|r| format!("{r}\n")).collect::<String>(),
    )
    .unwrap();
    let db = rusqlite::Connection::open(codex_home.join("state_5.sqlite")).unwrap();
    db.execute_batch("CREATE TABLE threads(id TEXT, rollout_path TEXT)")
        .unwrap();
    db.execute(
        "INSERT INTO threads VALUES (?1,?2)",
        rusqlite::params!["thread-worker-a", rollout.to_str().unwrap()],
    )
    .unwrap();
    mock.push(0.9);
    let blocked = stop(&w, &codex_home.join("missing"), "codex");
    assert_eq!(blocked["decision"], "block", "{blocked}");
    let id = question(
        &w,
        "grok",
        &thread,
        "Grok Bot을 등록해 주세요.",
        json!(["했다", "나중에"]),
        Some(vec!["Grok Bot 관리 콘솔에서 봇 등록"]),
        None,
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(id, "grok");
    mock.push(0.1);
    assert!(
        stop(&w, &codex_home.join("missing"), "codex")
            .get("decision")
            .is_none()
    );
}

#[path = "commander_secret_tests.rs"]
mod secret;

#[path = "commander_secret_recovery.rs"]
mod secret_recovery;

#[path = "action_turn.rs"]
mod action_turn;

#[path = "action_together.rs"]
mod together;

#[path = "commander_action_coverage.rs"]
mod coverage;
