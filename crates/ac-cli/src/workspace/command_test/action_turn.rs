use super::*;

fn check(w: &Workspace, mock: &MockDecisions, path: &std::path::Path, engine: &str, blocks: bool) {
    mock.push(0.9);
    let reply = stop(w, path, engine);
    if blocks {
        assert_eq!(reply["decision"], "block", "{reply}");
    } else {
        assert!(reply.get("decision").is_none(), "{reply}");
        assert!(
            reply["systemMessage"]
                .as_str()
                .is_some_and(|s| s.contains("Stop limit reached")),
            "{reply}"
        );
    }
}

#[test]
fn action_cap_counts_one_human_request_through_retries_and_corrections() {
    let (w, _, mock) = setup("claude");
    let mut rows = vec![("assistant", "Enable setting A.")];
    let transcript = |rows: &[(&str, &str)]| claude_transcript(&w, "turn.jsonl", rows);
    let path = transcript(&rows);
    for _ in 0..3 {
        check(&w, &mock, &path, "claude", true);
    }
    check(&w, &mock, &path, "claude", false);
    rows.push((
        "assistant",
        "To clarify, open the settings page and enable A.",
    ));
    check(&w, &mock, &transcript(&rows), "claude", false);
    let tail = json!({"type":"assistant","uuid":"after","parentUuid":null,"message":{"content":"Enable A."}});
    fs::write(&path, format!("{tail}\n")).unwrap();
    check(&w, &mock, &path, "claude", false);
    rows.extend([("user", "Now handle B."), ("assistant", "Register B.")]);
    for _ in 0..3 {
        check(&w, &mock, &transcript(&rows), "claude", true);
    }
    check(&w, &mock, &path, "claude", false);
    mock.push(0.9);
    let reply = super::super::said(super::super::hook_for(
        &w,
        "Stop",
        json!({"transcript_path":path,"stop_hook_active":true,"turn_id":"retry"}),
        &w.directory.path().join("run"),
        "claude",
    ));
    assert!(reply.contains("Stop limit reached"), "{reply}");
    rows.extend([
        ("user", "Correction. In the test project."),
        ("assistant", "Register B."),
    ]);
    check(&w, &mock, &transcript(&rows), "claude", true);
    rows.extend([
        ("user", "Enable setting A."),
        ("assistant", "Enable setting A."),
    ]);
    for _ in 0..3 {
        check(&w, &mock, &transcript(&rows), "claude", true);
    }
}

#[test]
fn action_cap_keeps_request_through_tool_rows_unknown_origin_and_resets() {
    let (w, _, mock) = setup("claude");
    let path = w.directory.path().join("tools.jsonl");
    let write = |rows: &[serde_json::Value]| {
        fs::write(
            &path,
            rows.iter()
                .map(|row| format!("{row}\n"))
                .collect::<String>(),
        )
        .unwrap();
    };
    let mut rows = vec![
        json!({"type":"user","uuid":"u0","parentUuid":null,"isSidechain":false,
            "origin":{"kind":"human"},"promptSource":"typed",
            "message":{"content":[{"type":"text","text":"Enable setting A."}]}}),
        json!({"type":"assistant","uuid":"m1","parentUuid":"u0","isSidechain":false,
            "message":{"content":[{"type":"text","text":"Enable setting A."}]}}),
        json!({"type":"assistant","uuid":"m2","parentUuid":"m1","isSidechain":false,
            "message":{"content":[{"type":"tool_use","id":"t1","name":"Read","input":{}}]}}),
        json!({"type":"user","uuid":"m3","parentUuid":"m2","isSidechain":false,
            "message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"ok"}]}}),
        json!({"type":"assistant","uuid":"m4","parentUuid":"m3","isSidechain":false,
            "message":{"content":[{"type":"text","text":"Open settings and enable A."}]}}),
    ];
    write(&rows);
    for _ in 0..3 {
        check(&w, &mock, &path, "claude", true);
    }
    check(&w, &mock, &path, "claude", false);
    rows.extend([
        json!({"type":"user","uuid":"m5","parentUuid":"m4","isSidechain":false,
            "promptSource":"typed","message":{"content":[{"type":"text","text":"Enable setting A."}]}}),
        json!({"type":"assistant","uuid":"m6","parentUuid":"m5","isSidechain":false,
            "message":{"content":[{"type":"text","text":"Enable setting A."}]}}),
    ]);
    write(&rows);
    check(&w, &mock, &path, "claude", false);
    mock.push(0.1);
    assert!(stop(&w, &path, "claude").get("decision").is_none());
    check(&w, &mock, &path, "claude", true);
}

#[test]
fn action_cap_ignores_nonhuman_codex_rows_and_counts_repeated_human_text() {
    let (w, _, mock) = setup("codex");
    let path = w.directory.path().join("rollout.jsonl");
    let mut f = fs::File::create(&path).unwrap();
    let mut append = |origin: &str, id: &str| {
        let user = json!({"type":"response_item","payload":{"type":"message","id":id,"role":"user",
            "internal_chat_message_metadata_passthrough":{"content_item_metadata":[{"provenance":{"type":origin}}]},
            "content":[{"type":"input_text","text":"Repeat"}]}});
        let answer = json!({"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Register B."}]}});
        writeln!(f, "{user}\n{answer}").unwrap();
    };
    append("user", "first");
    for _ in 0..3 {
        check(&w, &mock, &path, "codex", true);
    }
    for origin in ["harness", "unverified"] {
        append(origin, "generated");
        check(&w, &mock, &path, "codex", false);
    }
    append("user", "second");
    check(&w, &mock, &path, "codex", true);
}
