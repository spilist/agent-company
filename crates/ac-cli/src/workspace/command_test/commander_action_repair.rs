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
        ("status-quiet.jsonl", "사령관이 하실 일은 없습니다."),
        (
            "status-quiet-2.jsonl",
            "지금은 사령관이 하실 것이 없습니다.",
        ),
        (
            "status-quiet-now.jsonl",
            "사령관이 하실 일은 현재 없습니다.",
        ),
    ] {
        let transcript = claude_transcript(&w, name, &[("assistant", message)]);
        mock.fail_next(1);
        let output = stop(&w, &transcript, "claude");
        assert!(output.get("decision").is_none(), "{message}: {output}");
    }
    assert_eq!(mock.requests().len(), 7);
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

#[test]
fn a_lone_commander_task_statement_blocks_when_the_judge_is_unavailable() {
    for (name, message) in [
        ("lone-task.jsonl", "사령관이 하실 일은 Grok Bot 등록입니다."),
        (
            "lone-task-negation.jsonl",
            "사령관이 하실 일은 Grok Bot 등록입니다. 다른 작업은 없습니다.",
        ),
        (
            "lone-task-count.jsonl",
            "사령관이 하실 일은 한 가지입니다. Grok Bot 등록입니다.",
        ),
        (
            "lone-task-colon.jsonl",
            "사령관이 하실 일은 두 가지가 있습니다: Grok Bot 등록과 규칙 추가",
        ),
        (
            "lone-task-before-heading.jsonl",
            "Grok Bot을 등록해 주세요. 사령관이 하실 일은 두 가지입니다.",
        ),
        (
            "lone-task-after-next.jsonl",
            "사령관이 하실 일은 다음 단계에서 Grok Bot을 등록하는 것 같습니다.",
        ),
    ] {
        let (w, _thread, mock) = setup("claude");
        let transcript = claude_transcript(&w, name, &[("assistant", message)]);
        mock.fail_next(1);
        let output = stop(&w, &transcript, "claude");
        assert_eq!(output["decision"], "block", "{message}: {output}");
        assert!(
            output["reason"].as_str().unwrap().contains("Grok Bot"),
            "{message}: {output}"
        );
    }
}

#[test]
fn p1_list_heading_is_not_a_request_and_covered_items_pass() {
    let (w, thread, mock) = setup("claude");
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/commander_action_cases.json")).unwrap();
    let p1 = data["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["id"] == "P1")
        .unwrap()["text"]
        .as_str()
        .unwrap();
    for (key, body) in [
        (
            "p1-rule",
            "1. 접근 규칙에 `tag:grokbot`이 그 포트 하나에만 닿는 줄을 추가합니다. 줄은 그때 정확히 드리겠습니다.",
        ),
        (
            "p1-mcp",
            "2. Grok Bot에 주소와 `Authorization` 헤더를 넣습니다.",
        ),
    ] {
        w.apply(
            key,
            "worker-a",
            json!({
                "operation":"question","thread":thread,"basis":basis(&w,&thread),
                "body":body,"options":["했다","나중에"],"steps":["단계"],
                "respondent":"commander","affects":[],"alongside":true
            }),
        );
    }
    let transcript = claude_transcript(&w, "p1.jsonl", &[("assistant", p1)]);
    mock.fail_next(1);
    let output = stop(&w, &transcript, "claude");
    assert!(output.get("decision").is_none(), "{output}");
}

#[test]
fn p1_honorific_heading_is_covered_on_an_incomplete_board_with_a_positive_judge() {
    let (w, thread, mock) = setup("claude");
    let items = [
        (
            "p1-high-rule",
            "1. 접근 규칙에 `tag:grokbot`이 그 포트 하나에만 닿는 줄을 추가합니다. 줄은 그때 정확히 드리겠습니다.",
        ),
        (
            "p1-high-mcp",
            "2. Grok Bot에 주소와 `Authorization` 헤더를 넣습니다.",
        ),
    ];
    for (key, body) in items {
        w.apply(
            key,
            "worker-a",
            json!({
                "operation":"question","thread":thread,"basis":basis(&w,&thread),
                "body":body,"options":["했다","나중에"],"steps":["단계"],
                "respondent":"commander","affects":[],"alongside":true
            }),
        );
    }
    w.apply(
        "p1-high-long",
        "worker-a",
        json!({
            "operation":"question","thread":thread,"basis":basis(&w,&thread),
            "body":"Greenhouse roster for the weekend volunteers.",
            "options":["했다","나중에"],"steps":["Water the plants"],
            "grounds":"unrelated background ".repeat(1200),
            "respondent":"commander","affects":[],"alongside":true
        }),
    );
    let text = format!(
        "사령관께서 하실 일은 두 가지입니다.\n{}\n{}",
        items[0].1, items[1].1
    );
    let transcript = claude_transcript(&w, "p1-high.jsonl", &[("assistant", &text)]);
    mock.push(0.9);
    let output = stop(&w, &transcript, "claude");
    assert!(output.get("decision").is_none(), "{text}: {output}");
}

#[test]
fn a_substantive_commander_line_is_not_hidden_by_a_covered_request() {
    let (w, thread, mock) = setup("claude");
    question(
        &w,
        "tailscale",
        &thread,
        "Tailscale 접근 규칙에 한 줄을 추가해 주세요.",
        json!(["했다", "나중에"]),
        Some(vec!["Tailscale 콘솔에서 한 줄 추가"]),
        None,
    );
    for (name, text) in [
        (
            "header-first.jsonl",
            "사령관이 하실 일은 Grok Bot 등록입니다.\nTailscale 접근 규칙에 한 줄을 추가해 주세요.",
        ),
        (
            "header-second.jsonl",
            "Tailscale 접근 규칙에 한 줄을 추가해 주세요.\n사령관이 하실 일은 Grok Bot 등록입니다.",
        ),
    ] {
        let transcript = claude_transcript(&w, name, &[("assistant", text)]);
        mock.fail_next(1);
        let output = stop(&w, &transcript, "claude");
        assert_eq!(output["decision"], "block", "{text}: {output}");
        assert!(
            output["reason"].as_str().unwrap().contains("Grok Bot"),
            "{text}: {output}"
        );
    }
}

#[test]
fn a_vault_value_on_a_standalone_commander_line_is_never_echoed() {
    let long = format!(
        "사령관이 하실 일은 {} test-secret-key 등록입니다.",
        "가".repeat(143)
    );
    for (name, message) in [
        (
            "secret-line.jsonl",
            "사령관이 하실 일은 test-secret-key 등록입니다.".to_owned(),
        ),
        ("secret-line-cut.jsonl", long),
    ] {
        let (w, _thread, mock) = setup("claude");
        let transcript = claude_transcript(&w, name, &[("assistant", &message)]);
        for _ in 0..3 {
            let output = stop(&w, &transcript, "claude");
            assert_eq!(output["decision"], "block", "{output}");
            let text = serde_json::to_string(&output).unwrap();
            assert!(!text.contains("test-"), "{output}");
        }
        let output = stop(&w, &transcript, "claude");
        assert!(output.get("decision").is_none(), "{output}");
        assert!(
            output["systemMessage"]
                .as_str()
                .is_some_and(|text| text.contains("Stop limit reached")),
            "{output}"
        );
        let text = serde_json::to_string(&output).unwrap();
        assert!(!text.contains("test-"), "{output}");
        assert!(
            mock.requests().is_empty(),
            "the vault screen must stop the request before the API"
        );
    }
}

#[test]
fn a_multiline_vault_value_is_not_echoed_from_its_first_line() {
    let (w, _thread, mock) = setup("claude");
    import_vault(&w, "preview", "MULTI='fictional-first\nfictional-second'\n");
    let transcript = claude_transcript(
        &w,
        "secret-multiline.jsonl",
        &[(
            "assistant",
            "사령관이 하실 일은 fictional-first\nfictional-second 등록입니다.",
        )],
    );
    for _ in 0..3 {
        let output = stop(&w, &transcript, "claude");
        assert_eq!(output["decision"], "block", "{output}");
        assert!(
            !serde_json::to_string(&output)
                .unwrap()
                .contains("fictional-first"),
            "{output}"
        );
    }
    let output = stop(&w, &transcript, "claude");
    assert!(output.get("decision").is_none(), "{output}");
    assert!(
        output["systemMessage"]
            .as_str()
            .is_some_and(|text| text.contains("Stop limit reached")),
        "{output}"
    );
    assert!(
        !serde_json::to_string(&output)
            .unwrap()
            .contains("fictional-first"),
        "{output}"
    );
    assert!(
        mock.requests().is_empty(),
        "the vault screen must stop the request before the API"
    );
}

#[test]
fn a_positive_judge_blocks_reversed_transfer_on_an_incomplete_board() {
    let (w, thread, mock) = setup("claude");
    w.apply(
        "transfer-card",
        "worker-a",
        json!({
            "operation":"question", "thread":thread, "basis":basis(&w,&thread),
            "body":"Please transfer the project from Alice to Bob.",
            "options":["했다","나중에"], "steps":["Transfer the project from Alice to Bob"],
            "grounds":"background ".repeat(100), "respondent":"commander", "affects":[]
        }),
    );
    let transcript = claude_transcript(
        &w,
        "reverse-transfer.jsonl",
        &[(
            "assistant",
            "Please transfer the project from Bob to Alice.",
        )],
    );
    mock.push(0.99);
    let output = stop(&w, &transcript, "claude");
    assert_eq!(output["decision"], "block", "{output}");
    assert!(
        mock.requests()[0].body["input"]
            .as_str()
            .unwrap()
            .contains("unknown, not absent")
    );
}

#[test]
fn unordered_or_contextual_matches_do_not_cover_a_request_during_an_outage() {
    for (body, request) in [
        (
            "Please transfer the project from Alice to Bob.",
            "Please transfer the project from Bob to Alice.",
        ),
        (
            "Do not please transfer the project from Bob to Alice.",
            "Please transfer the project from Bob to Alice.",
        ),
        (
            "The quoted request was: Please transfer the project from Bob to Alice.",
            "Please transfer the project from Bob to Alice.",
        ),
    ] {
        let (w, thread, mock) = setup("claude");
        w.apply(
            "coverage-card",
            "worker-a",
            json!({
                "operation":"question", "thread":thread, "basis":basis(&w,&thread),
                "body":body, "options":["했다","나중에"], "steps":["Review the request"],
                "grounds":"background ".repeat(100), "respondent":"commander", "affects":[]
            }),
        );
        let transcript = claude_transcript(&w, "coverage-outage.jsonl", &[("assistant", request)]);
        mock.fail_next(1);
        let output = stop(&w, &transcript, "claude");
        assert_eq!(output["decision"], "block", "{body}: {output}");
    }
}
