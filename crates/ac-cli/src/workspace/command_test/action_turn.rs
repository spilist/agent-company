use super::*;

const ASK: &str = "Tailscale 접근 규칙에 한 줄을 추가해 주세요.";

/// Rows as Claude Code 2.1.354 and Codex write them, cut to the fields the adapters read.
struct Log<'a> {
    w: &'a Workspace,
    engine: &'a str,
    rows: Vec<Value>,
    turn: u32,
}

impl Log<'_> {
    /// A prompt sent while the turn runs: an attachment row in Claude, the same turn in Codex.
    fn queued(&mut self, text: &str) {
        if self.engine == "codex" {
            return self.codex("user", "input_text", json!({"type":"user"}), text);
        }
        self.row(
            json!({"type":"attachment","attachment":{"type":"queued_command",
            "commandMode":"prompt","origin":{"kind":"human"},"prompt":text}}),
        );
    }
    fn row(&mut self, mut row: Value) {
        let last = self.rows.last().map(|row| row["uuid"].clone());
        row["parentUuid"] = last.unwrap_or(Value::Null);
        row["uuid"] = json!(format!("r{}", self.rows.len()));
        row["isSidechain"] = json!(false);
        row["timestamp"] = json!(LATER);
        self.rows.push(row);
    }
    fn codex(&mut self, role: &str, part: &str, origin: Value, text: &str) {
        self.row(json!({"type":"response_item","payload":{"type":"message","role":role,
            "content":[{"type":part,"text":text}],
            "internal_chat_message_metadata_passthrough":{"turn_id":format!("t{}", self.turn),"content_item_metadata":[{"provenance":origin}]}}}));
    }
    fn person(&mut self, text: &str) {
        self.turn += 1;
        if self.engine == "codex" {
            return self.codex("user", "input_text", json!({"type":"user"}), text);
        }
        self.row(
            json!({"type":"user","origin":{"kind":"human"},"promptSource":"typed",
            "message":{"role":"user","content":text}}),
        );
    }
    fn says(&mut self, text: &str) {
        if self.engine == "codex" {
            return self.codex("assistant", "output_text", json!({"type":"model"}), text);
        }
        self.row(json!({"type":"assistant","message":{"role":"assistant","content":[{"type":"thinking","thinking":""}]}}));
        self.row(json!({"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":text}]}}));
    }
    fn feedback(&mut self, reason: &str) {
        if self.engine == "codex" {
            let text =
                format!("<hook_prompt hook_run_id=\"stop:5:/hooks.json\">{reason}</hook_prompt>");
            return self.codex(
                "user",
                "input_text",
                json!({"type":"harness","hook":true}),
                &text,
            );
        }
        self.row(json!({"type":"user","message":{"role":"user","content":format!("Stop hook feedback:\n{reason}")},
            "isMeta":true,"rowSource":"hook","hookText":true,"hookFeedback":{"event":"Stop","text_at":20}}));
        self.row(
            json!({"type":"attachment","attachment":{"type":"hook_blocking_error","hookName":"Stop",
            "hookEvent":"Stop","blockingError":{"blockingError":reason}}}),
        );
        self.row(json!({"type":"system","subtype":"stop_hook_summary"}));
    }
    fn stop(&self) -> Value {
        let path = self.w.directory.path().join("log.jsonl");
        let text: String = self.rows.iter().map(|row| format!("{row}\n")).collect();
        fs::write(&path, text).unwrap();
        stop(self.w, &path, self.engine)
    }
    fn blocked(&mut self) {
        let answer = self.stop();
        assert_eq!(answer["decision"], "block", "{answer}");
        self.feedback(answer["reason"].as_str().unwrap());
    }
}

fn log<'a>(w: &'a Workspace, engine: &'a str) -> Log<'a> {
    let mut log = Log {
        w,
        engine,
        rows: vec![],
        turn: 0,
    };
    log.person("work");
    log
}

#[test]
fn rewording_and_withdrawing_clear_the_block_in_both_clis() {
    for engine in ["claude", "codex"] {
        for (judged, answer) in [
            (true, "규칙은 제가 직접 추가했습니다."),
            (true, "앞의 요청은 취소합니다. 하실 일은 없습니다."),
            (false, "규칙은 제가 직접 추가했습니다."),
            (false, "앞의 요청은 취소합니다. 하실 일은 없습니다."),
            (false, "추가해 주세요라고 한 말은 취소합니다."),
            (false, "I withdraw the request. Nothing is needed."),
        ] {
            let (w, _, mock) = setup(engine);
            let mut log = log(&w, engine);
            log.says(ASK);
            let verdict = |p: f64| {
                if judged {
                    mock.push(p)
                } else {
                    mock.fail_next(1)
                }
            };
            verdict(0.9);
            log.blocked();
            log.says("Grok Bot도 등록해 주세요.");
            verdict(0.9);
            log.blocked();
            log.says(answer);
            verdict(0.1);
            let cleared = log.stop();
            assert!(
                cleared.get("decision").is_none(),
                "{engine} {answer}: {cleared}"
            );
            let seen = mock.requests();
            assert_eq!(seen.len(), 3);
            let input = seen[2].body["input"].as_str().unwrap();
            assert!(input.contains(answer) && !input.contains(ASK), "{input}");
        }
    }
}

#[test]
fn a_repeated_or_unanswered_request_stays_blocked_and_is_judged_once() {
    let (w, _, mock) = setup("claude");
    let mut log = log(&w, "claude");
    log.says(ASK);
    mock.push(0.9);
    log.blocked();
    log.blocked();
    for _ in 0..4 {
        log.says(ASK);
        log.blocked();
    }
    assert_eq!(mock.requests().len(), 1);
}

#[test]
fn a_stop_sent_back_for_another_reason_keeps_the_unjudged_request() {
    let (w, _, mock) = setup("claude");
    let mut log = log(&w, "claude");
    log.says(ASK);
    log.feedback("AC hook: Reply check skipped. Controller timed out after 2 seconds.");
    log.says("Understood.");
    mock.push(0.9);
    log.blocked();
    assert!(
        mock.requests()[0].body["input"]
            .as_str()
            .unwrap()
            .contains(ASK)
    );
}

#[test]
fn off_never_blocks_and_older_text_is_not_sent_after_turning_on() {
    let (w, thread, mock) = setup("claude");
    let mut log = log(&w, "claude");
    log.says(ASK);
    fs::remove_file(w.directory.path().join(ac_cli::decisions::SWITCH)).unwrap();
    let first = log.stop();
    assert!(first.get("decision").is_none(), "{first}");
    assert!(
        first.to_string().contains("First line"),
        "off still delivers messages: {first}"
    );
    assert_eq!(log.stop(), json!({}));
    let unread = w.directory.path().join("not-a-transcript");
    fs::create_dir(&unread).unwrap();
    assert_eq!(
        stop(&w, &unread, "claude"),
        json!({}),
        "off reads no transcript"
    );
    question(
        &w,
        "older",
        &thread,
        "Older board question text",
        json!(["a", "b"]),
        None,
        None,
    );
    std::thread::sleep(std::time::Duration::from_millis(50));
    switch(&w, "on");
    for old in ["2020-01-01T00:00:00Z", ""] {
        log.rows[0]["timestamp"] = json!(old);
        assert_eq!(
            log.stop(),
            json!({}),
            "a turn begun while off is left alone"
        );
    }
    assert!(mock.requests().is_empty());
    log.rows[0]["timestamp"] = json!(LATER);
    mock.push(0.9);
    log.blocked();
    let seen = mock.requests();
    let input = seen[0].body["input"].as_str().unwrap();
    assert!(!input.contains("Older board question"), "{input}");
    assert!(input.contains("unknown, not absent"), "{input}");
}

#[test]
fn a_new_card_reopens_judgment_of_the_same_text() {
    let (w, thread, mock) = setup("claude");
    let mut log = log(&w, "claude");
    log.says(ASK);
    mock.push(0.9);
    log.blocked();
    question(
        &w,
        "card",
        &thread,
        ASK,
        json!(["했다", "나중에"]),
        Some(vec!["콘솔에서 한 줄 추가"]),
        None,
    );
    mock.push(0.1);
    let cleared = log.stop();
    assert!(cleared.get("decision").is_none(), "{cleared}");
    assert_eq!(mock.requests().len(), 2);
}

#[test]
fn a_prompt_queued_during_the_turn_does_not_drop_the_unjudged_request() {
    for engine in ["claude", "codex"] {
        let (w, _, mock) = setup(engine);
        let mut log = log(&w, engine);
        log.says(ASK);
        log.queued("Also check the logs.");
        log.says("Logs are clean.");
        mock.push(0.9);
        log.blocked();
        let input = mock.requests()[0].body["input"].to_string();
        assert!(
            input.contains(ASK) && input.contains("Logs are clean."),
            "{engine}: {input}"
        );
        log.person("Next.");
        log.says("Done.");
        mock.push(0.1);
        assert!(log.stop().get("decision").is_none(), "{engine}");
        let input = mock.requests()[1].body["input"].to_string();
        assert!(!input.contains(ASK), "{engine}: a new prompt starts over");
    }
}

#[test]
fn taking_one_request_back_does_not_hide_another_during_an_outage() {
    let (w, _, mock) = setup("claude");
    for text in [
        "앞의 요청은 취소합니다. Grok Bot을 등록해 주세요.",
        "Grok Bot을 등록해 주셔야 하고 다른 하실 일은 없습니다.",
        "기존 구독을 취소해 주세요.",
        "사령관이 하실 일:\n- 기존 구독을 취소합니다.",
        "Tailscale 콘솔에서 키를 등록하는 것 외에 하실 일은 없습니다.",
        "I withdraw option A, which account should I use?",
    ] {
        let mut log = log(&w, "claude");
        log.says(text);
        mock.fail_next(1);
        log.blocked();
    }
}

#[test]
fn a_prompt_queued_after_a_block_does_not_bring_the_rejected_text_back() {
    for engine in ["claude", "codex"] {
        let (w, _, mock) = setup(engine);
        let mut log = log(&w, engine);
        log.says(ASK);
        mock.push(0.9);
        log.blocked();
        log.queued("Also check the logs.");
        log.says("규칙은 제가 직접 추가했습니다.");
        mock.push(0.1);
        assert!(log.stop().get("decision").is_none(), "{engine}");
        let input = mock.requests()[1].body["input"].to_string();
        assert!(!input.contains(ASK), "{engine}: {input}");
    }
}

#[test]
fn a_turn_holding_an_older_or_undated_line_is_not_sent() {
    for engine in ["claude", "codex"] {
        let (w, _, mock) = setup(engine);
        for at in [json!("2020-01-01T00:00:00Z"), json!("soon"), Value::Null] {
            let mut log = log(&w, engine);
            log.says(ASK);
            log.says("Done.");
            let line = log
                .rows
                .iter()
                .position(|row| row.to_string().contains(ASK))
                .unwrap();
            log.rows[line]["timestamp"] = at.clone();
            let answer = log.stop();
            assert!(answer.get("decision").is_none(), "{engine} {at}: {answer}");
            assert!(mock.requests().is_empty(), "{engine} {at}");
        }
    }
}

#[test]
fn simultaneous_stops_all_block_and_ask_the_judge_once() {
    let (w, _, mock) = setup("claude");
    let path = claude_transcript(&w, "same.jsonl", &[("assistant", ASK)]);
    mock.push(0.9);
    let children: Vec<_> = (0..5)
        .map(|_| {
            super::super::hook_for(
                &w,
                "Stop",
                json!({"transcript_path":path}),
                &w.directory.path().join("run"),
                "claude",
            )
        })
        .collect();
    for child in children {
        let answer: Value = serde_json::from_str(&super::super::said(child)).unwrap();
        assert_eq!(answer["decision"], "block", "{answer}");
    }
    assert_eq!(mock.requests().len(), 1);
}

#[test]
fn tool_results_do_not_start_a_new_turn() {
    let (w, _, mock) = setup("claude");
    let mut log = log(&w, "claude");
    log.says(ASK);
    log.row(json!({"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Read","input":{}}]}}));
    log.row(json!({"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"ok"}]}}));
    log.says("Logs are clean.");
    mock.push(0.9);
    log.blocked();
    let input = mock.requests()[0].body["input"].to_string();
    assert!(
        input.contains(ASK) && input.contains("Logs are clean."),
        "{input}"
    );
}

#[test]
fn an_unverified_codex_row_does_not_start_a_new_turn() {
    let (w, _, mock) = setup("codex");
    let mut log = log(&w, "codex");
    log.says(ASK);
    log.turn += 1;
    log.codex(
        "user",
        "input_text",
        json!({"type":"unverified"}),
        "generated",
    );
    log.says("Logs are clean.");
    mock.push(0.9);
    log.blocked();
    let input = mock.requests()[0].body["input"].to_string();
    assert!(
        input.contains(ASK) && input.contains("Logs are clean."),
        "{input}"
    );
}
