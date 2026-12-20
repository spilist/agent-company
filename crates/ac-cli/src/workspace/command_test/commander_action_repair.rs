use super::*;

#[test]
fn a_status_report_is_not_blocked_by_the_local_fallback_when_the_judge_is_unavailable() {
    let (w, _thread, mock) = setup("claude");
    for (name, message) in [
        (
            "status-en.jsonl",
            "I checked which provider timed out; nothing to do.",
        ),
        (
            "status-ko.jsonl",
            "어느 쪽이 문제인지 확인했다. 할 일 없다.",
        ),
        (
            "status-choose.jsonl",
            "I will choose the fallback provider later; nothing to do.",
        ),
        ("status-soft.jsonl", "괜찮으신지 확인했습니다. 할 일 없다."),
    ] {
        let transcript = claude_transcript(&w, name, &[("assistant", message)]);
        mock.fail_next(1);
        let output = stop(&w, &transcript, "claude");
        assert!(output.get("decision").is_none(), "{message}: {output}");
    }
    assert_eq!(mock.requests().len(), 4);
}

#[test]
fn a_long_unrelated_card_does_not_hide_the_matching_decision_from_the_judge() {
    let (w, thread, mock) = setup("claude");
    let transcript = claude_transcript(
        &w,
        "long-card.jsonl",
        &[("assistant", "Tailscale 접근 규칙에 한 줄을 추가해 주세요.")],
    );
    w.apply(
        "wip-more",
        "commander",
        json!({"operation":"wip","limit":8,"reason":"Test many open cards"}),
    );
    for index in 0..5 {
        let key = format!("other-thread-{index}");
        let other = w.apply(
            &key,
            "commander",
            json!({
                "operation":"open","title":format!("Other task {index}"),
                "body":"Other request","requirements":"Stay separate.",
                "session":null,"consumer":"commander"
            }),
        )["result"]["object"]
            .as_str()
            .unwrap()
            .to_owned();
        let late = format!("나중에 {}", "x".repeat(230));
        w.apply(
            &format!("unrelated-long-{index}"),
            "worker-a",
            json!({
                "operation":"question","thread":other,"basis":basis(&w,&other),
                "body":format!("Greenhouse roster {index} {}.", "volunteers ".repeat(65)),
                "options":["했다", late],
                "steps":[format!("Water the plants {}.", "carefully ".repeat(44))],
                "grounds":"background ".repeat(34),
                "respondent":"commander","affects":[]
            }),
        );
    }
    let matching = question(
        &w,
        "matching",
        &thread,
        "Tailscale 접근 규칙에 한 줄을 추가해 주세요.",
        json!(["했다", "나중에"]),
        Some(vec!["Tailscale 콘솔에서 한 줄 추가"]),
        None,
    );
    assert_eq!(matching["steps"], json!(["Tailscale 콘솔에서 한 줄 추가"]));
    mock.push_for("Tailscale 콘솔에서 한 줄 추가", 0.1, 0.9);
    let output = stop(&w, &transcript, "claude");
    assert!(output.get("decision").is_none(), "{output}");
    let seen = mock.requests();
    assert_eq!(seen.len(), 1);
    let input = seen[0].body["input"].as_str().unwrap();
    assert!(
        input.contains("steps=Tailscale 콘솔에서 한 줄 추가"),
        "{input}"
    );
    assert!(input.contains("unknown, not absent"), "{input}");
}

#[test]
fn an_incomplete_board_blocks_an_uncovered_request_with_a_positive_probability() {
    let (w, thread, mock) = setup("claude");
    let transcript = claude_transcript(
        &w,
        "incomplete-uncovered.jsonl",
        &[("assistant", "Grok Bot을 등록해 주세요.")],
    );
    w.apply(
        "long-tailscale-card",
        "worker-a",
        json!({
            "operation":"question","thread":thread,"basis":basis(&w,&thread),
            "body":"Tailscale 접근 규칙에 한 줄을 추가해 주세요.",
            "options":["했다","나중에"],
            "steps":["Tailscale 콘솔에서 한 줄 추가"],
            "grounds":"unrelated background ".repeat(1200),
            "respondent":"commander","affects":[]
        }),
    );
    mock.push(0.9);
    let output = stop(&w, &transcript, "claude");
    assert_eq!(output["decision"], "block", "{output}");
    assert!(
        output["reason"].as_str().unwrap().contains("Grok Bot"),
        "{output}"
    );
    let seen = mock.requests();
    assert_eq!(seen.len(), 1);
    assert!(
        seen[0].body["input"]
            .as_str()
            .unwrap()
            .contains("unknown, not absent")
    );
}

#[test]
fn an_incomplete_board_blocks_a_recognized_action_with_unrecognized_prose() {
    let (w, thread, mock) = setup("claude");
    let transcript = claude_transcript(
        &w,
        "incomplete-mixed.jsonl",
        &[(
            "assistant",
            "Tailscale 접근 규칙에 한 줄을 추가해 주세요.\nCould you register the Grok Bot?",
        )],
    );
    w.apply(
        "mixed-card",
        "worker-a",
        json!({
            "operation":"question","thread":thread,"basis":basis(&w,&thread),
            "body":"Tailscale 접근 규칙에 한 줄을 추가해 주세요.",
            "options":["했다","나중에"],
            "steps":["Tailscale 콘솔에서 한 줄 추가"],
            "grounds":"unrelated background ".repeat(1200),
            "respondent":"commander","affects":[]
        }),
    );
    mock.push(0.9);
    let output = stop(&w, &transcript, "claude");
    assert_eq!(output["decision"], "block", "{output}");
}

#[test]
fn an_incomplete_board_still_trusts_a_positive_for_unrecognized_prose() {
    let (w, thread, mock) = setup("claude");
    let transcript = claude_transcript(
        &w,
        "incomplete-prose.jsonl",
        &[("assistant", "Could you add a line to the Tailscale ACLs?")],
    );
    w.apply(
        "long-other-card",
        "worker-a",
        json!({
            "operation":"question","thread":thread,"basis":basis(&w,&thread),
            "body":"Greenhouse roster for the weekend volunteers.",
            "options":["했다","나중에"],
            "steps":["Water the plants"],
            "grounds":"unrelated background ".repeat(1200),
            "respondent":"commander","affects":[]
        }),
    );
    mock.push(0.9);
    let output = stop(&w, &transcript, "claude");
    assert_eq!(output["decision"], "block", "{output}");
}

#[test]
fn an_incomplete_board_marks_omitted_scope_unknown_and_rejects_its_positive() {
    let (w, thread, mock) = setup("claude");
    let transcript = claude_transcript(
        &w,
        "incomplete.jsonl",
        &[("assistant", "Tailscale 접근 규칙에 한 줄을 추가해 주세요.")],
    );
    let grounds = "unrelated background ".repeat(1200);
    w.apply(
        "truncated-card",
        "worker-a",
        json!({
            "operation":"question","thread":thread,"basis":basis(&w,&thread),
            "body":"Tailscale 접근 규칙에 한 줄을 추가해 주세요.",
            "options":["했다","나중에"],
            "steps":["Tailscale 콘솔에서 한 줄 추가"],
            "grounds":grounds,"respondent":"commander","affects":[]
        }),
    );
    mock.push(0.9);
    let output = stop(&w, &transcript, "claude");
    assert!(output.get("decision").is_none(), "{output}");
    let seen = mock.requests();
    assert_eq!(seen.len(), 1);
    let input = seen[0].body["input"].as_str().unwrap();
    assert!(input.contains("unknown, not absent"), "{input}");
    assert!(
        input.contains("Tailscale 콘솔에서 한 줄 추가"),
        "the matching card's steps stay visible: {input}"
    );
}
