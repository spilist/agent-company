use super::*;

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
