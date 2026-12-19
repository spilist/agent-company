use super::*;
use std::process::Command;

#[test]
fn a_long_turn_tail_low_probability_does_not_waive_an_omitted_direct_request() {
    let (w, _thread, mock) = setup("claude");
    let request = "Tailscale 접근 규칙에 한 줄을 추가해 주세요.";
    let mut explanation = String::new();
    while explanation.len() < 36_000 {
        explanation.push_str("확인 기록: 공급자 응답 시간과 로그를 살펴봤습니다.\n");
    }
    let transcript = claude_transcript(
        &w,
        "long-tail.jsonl",
        &[("assistant", &format!("{request}\n{explanation}"))],
    );
    mock.push(0.0);
    let output = stop(&w, &transcript, "claude");
    let seen = mock.requests();
    assert_eq!(seen.len(), 1);
    let input = seen[0].body["input"].as_str().unwrap();
    assert!(
        !input.contains(request),
        "the judge only sees the tail and never the request: {input}"
    );
    assert_eq!(output["decision"], "block", "{output}");
    assert!(
        output["reason"].as_str().unwrap().contains("Tailscale"),
        "{output}"
    );
}

#[test]
fn a_region_choice_with_options_does_not_require_steps_or_done() {
    let (w, thread, mock) = setup("claude");
    let transcript = claude_transcript(
        &w,
        "region.jsonl",
        &[("assistant", "배포 지역을 선택해 주세요.")],
    );
    question(
        &w,
        "region",
        &thread,
        "배포 지역을 선택해 주세요.",
        json!(["서울", "도쿄"]),
        None,
        None,
    );
    mock.push(0.1);
    let output = stop(&w, &transcript, "claude");
    assert!(output.get("decision").is_none(), "{output}");
}

#[test]
fn a_second_device_login_is_not_covered_by_one_word_when_the_judge_is_unavailable() {
    let (w, thread, mock) = setup("claude");
    let transcript = claude_transcript(
        &w,
        "two-devices.jsonl",
        &[(
            "assistant",
            "장치 A에 로그인해 주세요.\n장치 B에 로그인해 주세요.",
        )],
    );
    question(
        &w,
        "device-a",
        &thread,
        "장치 A에 로그인해 주세요.",
        json!(["했다", "나중에"]),
        Some(vec!["장치 A에서 ac 로그인"]),
        None,
    );
    mock.fail_next(1);
    let output = stop(&w, &transcript, "claude");
    assert_eq!(output["decision"], "block", "{output}");
    assert!(
        output["reason"].as_str().unwrap().contains("장치 B"),
        "{output}"
    );
}

#[test]
fn a_second_device_login_is_not_waived_by_a_positive_on_an_incomplete_board() {
    let (w, thread, mock) = setup("claude");
    let transcript = claude_transcript(
        &w,
        "two-devices-incomplete.jsonl",
        &[(
            "assistant",
            "장치 A에 로그인해 주세요.\n장치 B에 로그인해 주세요.",
        )],
    );
    w.apply(
        "device-a",
        "worker-a",
        json!({
            "operation":"question","thread":thread,"basis":basis(&w,&thread),
            "body":"장치 A에 로그인해 주세요.","options":["했다","나중에"],
            "steps":["장치 A에서 ac 로그인"],
            "grounds":"A note: a device rule about 장치 A and 장치 B is unrelated. ".repeat(250),
            "respondent":"commander","affects":[]
        }),
    );
    mock.push(0.9);
    let output = stop(&w, &transcript, "claude");
    assert_eq!(output["decision"], "block", "{output}");
    assert!(
        output["reason"].as_str().unwrap().contains("장치 B"),
        "{output}"
    );
    let seen = mock.requests();
    assert!(
        seen[0].body["input"]
            .as_str()
            .unwrap()
            .contains("unknown, not absent")
    );
}

#[test]
fn alongside_decisions_stay_open_through_another_decision_correction_and_completion() {
    let (w, thread, _mock) = setup("claude");
    let ask = |key: &str, body: &str, steps: &[&str], supersedes: Option<&str>| {
        let mut command = json!({
            "operation":"question","thread":thread,"basis":basis(&w,&thread),
            "body":body,"options":["했다","나중에"],"steps":steps,
            "respondent":"commander","affects":[],
            "alongside": supersedes.is_none()
        });
        if let Some(target) = supersedes {
            command["supersedes"] = json!(target);
        }
        w.apply(key, "worker-a", command)["result"].clone()
    };
    let first = ask(
        "parallel-a",
        "장치 A에 로그인해 주세요.",
        &["장치 A에서 ac 로그인"],
        None,
    );
    let second = ask(
        "parallel-b",
        "장치 B에 로그인해 주세요.",
        &["장치 B에서 ac 로그인"],
        None,
    );
    let first_id = first["id"].as_str().unwrap().to_owned();
    let second_id = second["id"].as_str().unwrap().to_owned();
    let view = w.show();
    for id in [&first_id, &second_id] {
        let q = view["questions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|q| q["id"] == id.as_str())
            .unwrap();
        assert_eq!(q["state"], "yours", "{q}");
        assert_eq!(q["current"], true, "{q}");
        assert!(q["superseded_by"].is_null(), "{q}");
    }
    let corrected = ask(
        "parallel-a-corrected",
        "장치 A에 다시 로그인해 주세요.",
        &["장치 A에서 ac 다시 로그인"],
        Some(&first_id),
    );
    let corrected_id = corrected["id"].as_str().unwrap().to_owned();
    assert_eq!(corrected["supersedes"], first_id.as_str());
    let view = w.show();
    let by_id = |view: &Value, id: &str| {
        view["questions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|q| q["id"] == id)
            .unwrap()
            .clone()
    };
    assert_eq!(by_id(&view, &first_id)["state"], "superseded");
    assert_eq!(by_id(&view, &corrected_id)["superseded_by"], Value::Null);
    assert_eq!(by_id(&view, &second_id)["state"], "yours");
    assert_eq!(by_id(&view, &second_id)["current"], true);
    w.apply(
        "parallel-a-answer",
        "commander",
        json!({
            "operation":"answer","thread":thread,"question":corrected_id,
            "basis":corrected["response_basis"],"body":"했다"
        }),
    );
    let view = w.show();
    assert_eq!(by_id(&view, &corrected_id)["state"], "answered");
    assert_eq!(by_id(&view, &second_id)["state"], "yours");
    assert_eq!(by_id(&view, &second_id)["current"], true);
    assert!(
        view["decisions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|decision| decision["question"] == second_id.as_str()),
        "{view}"
    );
}

#[test]
fn cli_ask_alongside_keeps_an_existing_open_question_on_the_thread() {
    let (w, thread, _mock) = setup("claude");
    question(
        &w,
        "existing-open",
        &thread,
        "장치 A에 로그인해 주세요.",
        json!(["했다", "나중에"]),
        Some(vec!["장치 A에서 ac 로그인"]),
        None,
    );
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args([
            "workspace",
            "ask",
            &thread,
            "장치 B에 로그인해 주세요.",
            "--alongside",
            "--option",
            "했다",
            "--option",
            "나중에",
            "--step",
            "장치 B에서 ac 로그인",
        ])
        .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
        .env("AC_SESSION_CREDENTIAL", w.credential("worker-a"))
        .env_remove("AC_REPLY_KEY")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let view = w.show();
    let open = view["questions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|q| q["state"] == "yours")
        .count();
    assert_eq!(open, 2, "{view}");
}

fn cli_ask(w: &Workspace, thread: &str, args: &[&str]) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command
        .args(["workspace", "ask", thread])
        .args(args)
        .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
        .env("AC_SESSION_CREDENTIAL", w.credential("worker-a"))
        .env_remove("AC_REPLY_KEY");
    command.output().unwrap()
}

fn make_stale(w: &Workspace, thread: &str) {
    w.apply(
        "revise-stale",
        "commander",
        json!({
            "operation":"revise","task":thread,
            "expected":basis(w,thread)["task"]["expected"],
            "title":"Changed task","requirements":"Changed criteria after the question.",
            "consumer":"worker-a","reason":"The requirements changed."
        }),
    );
}

fn question_by_id<'a>(view: &'a Value, id: &str) -> &'a Value {
    view["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == id)
        .unwrap()
}

#[test]
fn a_device_label_only_in_unrelated_grounds_does_not_cover_another_request() {
    let (w, thread, mock) = setup("claude");
    let transcript = claude_transcript(
        &w,
        "label-grounds.jsonl",
        &[("assistant", "장치 A에 로그인해 주세요.")],
    );
    w.apply(
        "device-b-with-english-grounds",
        "worker-a",
        json!({
            "operation":"question","thread":thread,"basis":basis(&w,&thread),
            "body":"장치 B에 로그인해 주세요.","options":["했다","나중에"],
            "steps":["장치 B에서 ac 로그인"],
            "grounds":"A note: a device rule about 장치 A is unrelated. ".repeat(250),
            "respondent":"commander","affects":[]
        }),
    );
    mock.fail_next(1);
    let output = stop(&w, &transcript, "claude");
    assert_eq!(output["decision"], "block", "{output}");
    assert!(
        output["reason"].as_str().unwrap().contains("장치 A"),
        "{output}"
    );
}

#[test]
fn alongside_questions_survive_a_later_ordinary_question() {
    let (w, thread, _mock) = setup("claude");
    let ask = |key: &str, body: &str, alongside: bool| {
        w.apply(
            key,
            "worker-a",
            json!({
                "operation":"question","thread":thread,"basis":basis(&w,&thread),
                "body":body,"options":["했다","나중에"],"steps":[format!("{body} 단계")],
                "respondent":"commander","affects":[],"alongside":alongside
            }),
        )["result"]
            .clone()
    };
    let a = ask("keep-a", "장치 A에 로그인해 주세요.", true)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let b = ask("keep-b", "장치 B에 로그인해 주세요.", true)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let c = ask("plain-c", "장치 C에 로그인해 주세요.", false)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let view = w.show();
    for id in [&a, &b, &c] {
        let q = question_by_id(&view, id);
        assert_eq!(q["state"], "yours", "{q}");
        assert_eq!(q["current"], true, "{q}");
    }
    w.apply(
        "answer-b",
        "commander",
        json!({
            "operation":"answer","thread":thread,"question":b,
            "basis":question_by_id(&view, &b)["response_basis"],"body":"했다"
        }),
    );
    let view = w.show();
    assert_eq!(question_by_id(&view, &b)["state"], "answered");
    assert_eq!(question_by_id(&view, &a)["state"], "yours");
    assert_eq!(question_by_id(&view, &c)["state"], "yours");
}

#[test]
fn a_later_respondent_question_cannot_implicitly_supersede_an_earlier_commander_question() {
    let (w, thread, _mock) = setup("claude");
    w.apply(
        "commander-q0",
        "worker-a",
        json!({
            "operation":"question","thread":thread,"basis":basis(&w,&thread),
            "body":"장치 Z0에 로그인해 주세요.","options":["했다","나중에"],
            "steps":["장치 Z0에서 ac 로그인"],"respondent":"commander","affects":[]
        }),
    );
    w.apply(
        "alongside-q1",
        "worker-a",
        json!({
            "operation":"question","thread":thread,"basis":basis(&w,&thread),
            "body":"장치 Z1에 로그인해 주세요.","options":["했다","나중에"],
            "steps":["장치 Z1에서 ac 로그인"],"respondent":"commander","affects":[],"alongside":true
        }),
    );
    let q2 = w.apply(
        "worker-q2",
        "worker-a",
        json!({
            "operation":"question","thread":thread,"basis":basis(&w,&thread),
            "body":"작업자 확인 질문인가요?","options":["예","아니오"],
            "respondent":"automat","affects":[]
        }),
    )["result"]
        .clone();
    let q2_id = q2["id"].as_str().unwrap().to_owned();
    let view = w.show();
    for id in ["commander-q0", "alongside-q1"] {
        let q = question_by_id(&view, id);
        assert_eq!(q["state"], "yours", "{q}");
        assert_eq!(q["current"], true, "{q}");
        assert!(q["superseded_by"].is_null(), "{q}");
    }
    assert_eq!(question_by_id(&view, &q2_id)["supersedes"], Value::Null);
    assert!(question_by_id(&view, &q2_id)["current"].as_bool().unwrap());
}

#[test]
fn cli_alongside_succeeds_when_the_existing_question_is_stale() {
    let (w, thread, _mock) = setup("claude");
    question(
        &w,
        "stale-open",
        &thread,
        "장치 A에 로그인해 주세요.",
        json!(["했다", "나중에"]),
        Some(vec!["장치 A에서 ac 로그인"]),
        None,
    );
    make_stale(&w, &thread);
    let before = w.show();
    assert_eq!(question_by_id(&before, "stale-open")["state"], "stale");
    let output = cli_ask(
        &w,
        &thread,
        &[
            "장치 B에 로그인해 주세요.",
            "--alongside",
            "--option",
            "했다",
            "--option",
            "나중에",
            "--step",
            "장치 B에서 ac 로그인",
        ],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let view = w.show();
    assert_eq!(question_by_id(&view, "stale-open")["state"], "stale");
    let open = view["questions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|q| q["state"] == "yours" && q["current"] == true)
        .count();
    assert_eq!(open, 1, "{view}");
}

#[test]
fn question_context_finds_every_stale_question_after_alongside_deposits() {
    let (w, thread, _mock) = setup("claude");
    for (key, body) in [
        ("stale-q1", "장치 A에 로그인해 주세요."),
        ("stale-q2", "장치 B에 로그인해 주세요."),
    ] {
        w.apply(
            key,
            "worker-a",
            json!({
                "operation":"question","thread":thread,"basis":basis(&w,&thread),
                "body":body,"options":["했다","나중에"],"steps":[format!("{body} 단계")],
                "respondent":"commander","affects":[],"alongside":true
            }),
        );
    }
    make_stale(&w, &thread);
    let view = w.show();
    assert_eq!(question_by_id(&view, "stale-q1")["state"], "stale");
    assert_eq!(question_by_id(&view, "stale-q2")["state"], "stale");
    for body in ["장치 C에 로그인해 주세요.", "장치 D에 로그인해 주세요."] {
        let output = cli_ask(
            &w,
            &thread,
            &[
                body,
                "--option",
                "했다",
                "--option",
                "나중에",
                "--step",
                "콘솔에서 로그인",
            ],
        );
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let view = w.show();
    assert_eq!(question_by_id(&view, "stale-q1")["state"], "superseded");
    assert_eq!(question_by_id(&view, "stale-q2")["state"], "superseded");
    let open = view["questions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|q| q["state"] == "yours" && q["current"] == true)
        .count();
    assert_eq!(open, 2, "{view}");
}
