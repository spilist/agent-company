use super::*;
use serde_json::json;
use std::path::Path;

#[test]
fn only_a_user_event_of_a_known_adapter_is_a_source() {
    let event = |role: &str| -> Event {
        let record = json!({"payload":{"uuid":"u", "sessionId":"s", "origin":{"kind":"human"}}});
        serde_json::from_value(json!({"id":"e", "timestamp":"t", "kind":"message", "role":role, "origin":"user", "content":[], "record":record})).unwrap()
    };
    assert!(citable(Some("claude"), &event("user")) && citable(None, &event("user")));
    assert!(!citable(Some("claude"), &event("assistant")));
    assert!(!citable(Some("absent"), &event("user")));
    assert_eq!(marks(Some("absent"), &event("user")), Marks::default());
    assert!(
        record(
            Some("absent"),
            &json!({"type":"session_meta", "payload":{"id":"s"}})
        )
        .is_err()
    );
}

#[test]
fn the_codex_adapter_locates_a_session_in_its_own_home_and_ignores_a_path_it_is_given() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, own) = (tmp.path().join("home"), tmp.path().join("own"));
    for (folder, path) in [
        (home.join(".codex"), "/from-home"),
        (own.clone(), "/from-own"),
    ] {
        std::fs::create_dir_all(&folder).unwrap();
        let state = rusqlite::Connection::open(folder.join("state_5.sqlite")).unwrap();
        let rows = format!(
            "CREATE TABLE threads(id TEXT, rollout_path TEXT); INSERT INTO threads VALUES ('s', '{path}')"
        );
        state.execute_batch(&rows).unwrap();
    }
    let codex = agent("codex").unwrap();
    let vars = |named: bool| {
        move |name: &str| match name {
            "HOME" => Some(home.clone().into()),
            "CODEX_HOME" if named => Some(own.clone().into()),
            _ => None,
        }
    };
    let located = |vars: &Vars| codex.locate(vars, "s", Some("/given"));
    assert_eq!(
        located(&vars.clone()(false)).unwrap(),
        Path::new("/from-home")
    );
    assert_eq!(located(&vars(true)).unwrap(), Path::new("/from-own"));
    assert!(located(&|_| None).is_err());
}

#[test]
fn a_hook_event_has_one_shape_and_the_rest_is_ignored() {
    let hook = |event: Value| hook(&event);
    assert_eq!(hook(json!({"hook_event_name":"Stop"})).unwrap(), None);
    let other = hook(json!({"hook_event_name":"SessionStart", "source":"other"})).unwrap();
    assert_eq!(other.unwrap().moment, Moment::Other);
    let unfilled = hook(json!({"hook_event_name":"UserPromptSubmit", "session_id":"s"}));
    assert_eq!(unfilled.unwrap().unwrap().prompt, None);
    assert!(hook(json!({"hook_event_name":"SessionStart", "source":"clear"})).is_err());
    let prompt = json!({"hook_event_name":"UserPromptSubmit", "session_id":"s", "turn_id":"t", "prompt":"p", "transcript_path":""});
    let expected = Hook {
        moment: Moment::Prompt,
        session: "s".into(),
        turn: "t".into(),
        prompt: Some("p".into()),
        transcript: None,
    };
    assert_eq!(hook(prompt).unwrap(), Some(expected));
    let compact = json!({"hook_event_name":"SessionStart", "source":"compact", "session_id":"s", "prompt":"p", "transcript_path":"/log"});
    let compact = hook(compact).unwrap().unwrap();
    assert_eq!((compact.moment, compact.prompt), (Moment::Compact, None));
    assert_eq!(compact.transcript.as_deref(), Some("/log"));
}
