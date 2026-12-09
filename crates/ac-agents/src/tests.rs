use super::*;
use serde_json::json;

fn event(payload: Value) -> Event {
    let record = json!({"payload": payload});
    serde_json::from_value(json!({"id":"e", "timestamp":"t", "kind":"message", "role":"user", "origin":"user", "content":[], "record":record})).unwrap()
}

#[test]
fn a_recorded_adapter_is_asked_alone_and_its_own_rule_still_decides_ownership() {
    let user = json!([{"provenance":{"type":"user"}}]);
    let codex = json!({"type":"message", "id":"m", "role":"user", "internal_chat_message_metadata_passthrough":{"content_item_metadata":user}});
    let claude = json!({"uuid":"u", "sessionId":"s", "origin":{"kind":"human"}});
    for (name, other, row, identity) in [
        ("codex", "claude", codex, "id"),
        ("claude", "codex", claude, "sessionId"),
    ] {
        let owned = event(row.clone());
        for recorded in [None, Some(name)] {
            assert!(
                marks(recorded, &owned).person && citable(recorded, &owned),
                "{name}"
            );
        }
        assert!(!marks(Some(other), &owned).person && !citable(Some(other), &owned));
        assert!(!citable(Some("absent"), &owned));
        let mut row = row;
        row.as_object_mut().unwrap().remove(identity);
        let unowned = event(row);
        for recorded in [None, Some(name)] {
            assert_eq!(marks(recorded, &unowned), Marks::default(), "{name}");
            assert!(!citable(recorded, &unowned), "{name}");
        }
    }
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
        let other = hook(json!({"hook_event_name":"SessionStart", "source":"other"})).unwrap();
        assert_eq!(other.unwrap().moment, Moment::Other, "{id}");
        let unfilled = hook(json!({"hook_event_name":"UserPromptSubmit", "session_id":"s"}));
        assert_eq!(unfilled.unwrap().unwrap().prompt, None, "{id}");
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
