use super::*;
use serde_json::json;

fn turns(name: &str, records: Value) -> Vec<(&'static str, String)> {
    let turns = agent(name).unwrap().turns(records.as_array().unwrap());
    let pair = |turn: Turn| (turn.origin, turn.text);
    turns.into_iter().map(pair).collect()
}

#[test]
fn shown_turns_keep_the_rules_of_the_earlier_tail_readers_where_decode_differs() {
    let human = json!({"kind":"human"});
    let queued =
        json!({"type":"queued_command", "commandMode":"prompt", "prompt":"queued", "origin":human});
    let reply = |text: &str| json!({"content":[{"type":"text", "text":text}]});
    let transcript = json!([
        {"type":"user", "uuid":"a", "message":{"content":"first"}, "promptSource":"typed", "origin":human},
        {"type":"attachment", "uuid":"b", "parentUuid":"a", "attachment":queued},
        {"type":"assistant", "uuid":"c", "parentUuid":"b", "message":reply("reply")},
        {"type":"assistant", "uuid":"d", "parentUuid":"c", "message":reply("API error"), "isApiErrorMessage":true},
    ]);
    let shown = [
        ("user", "first"),
        ("assistant", "reply"),
        ("assistant", "API error"),
    ];
    assert_eq!(
        turns("claude", transcript),
        shown.map(|(origin, text)| (origin, text.into()))
    );
    let message = |role: &str, part: &str, text: &str, channel: &str| json!({"type":"response_item", "payload":{"type":"message", "role":role, "channel":channel, "content":[{"type":part, "text":text}]}});
    let rollout = json!([
        message("user", "input_text", "task", "final"),
        message("user", "input_text", "<environment_context>", "final"),
        message("assistant", "output_text", "done", "final"),
        message("assistant", "output_text", "private", "analysis"),
    ]);
    let shown = [
        ("unknown", "task"),
        ("assistant", "done"),
        ("assistant", "private"),
    ];
    assert_eq!(
        turns("codex", rollout),
        shown.map(|(origin, text)| (origin, text.into()))
    );
}

#[test]
fn every_adapter_reports_a_hook_event_in_one_shape_and_ignores_the_rest() {
    for (id, agent) in AGENTS {
        let hook = |event: Value| agent.hook(&event);
        assert_eq!(
            hook(json!({"hook_event_name":"Stop"})).unwrap(),
            None,
            "{id}"
        );
        let other = json!({"hook_event_name":"SessionStart", "source":"other", "session_id":"s"});
        assert_eq!(hook(other).unwrap(), None, "{id}");
        assert!(hook(json!({"hook_event_name":"UserPromptSubmit", "session_id":"s"})).is_err());
        assert!(hook(json!({"hook_event_name":"SessionStart", "source":"clear"})).is_err());
        let prompt = json!({"hook_event_name":"UserPromptSubmit", "session_id":"s", "turn_id":"t", "prompt":"p", "transcript_path":""});
        let expected = Hook {
            moment: Moment::Prompt,
            session: "s".into(),
            turn: "t".into(),
            prompt: Some("p".into()),
            transcript: None,
        };
        assert_eq!(hook(prompt).unwrap(), Some(expected), "{id}");
        let compact = json!({"hook_event_name":"SessionStart", "source":"compact", "session_id":"s", "prompt":"p", "transcript_path":"/log"});
        let compact = hook(compact).unwrap().unwrap();
        assert_eq!(
            (compact.moment, compact.prompt),
            (Moment::Compact, None),
            "{id}"
        );
        assert_eq!(compact.transcript.as_deref(), Some("/log"), "{id}");
    }
}
