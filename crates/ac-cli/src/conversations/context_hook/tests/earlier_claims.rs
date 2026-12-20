use super::*;

#[test]
fn a_compacted_session_still_shows_the_experiment_it_claimed_before_later_narration() {
    let tmp = tempdir().unwrap();
    let (state, codex) = (tmp.path().join("state"), tmp.path().join("codex"));
    let human = json!({"origin":{"kind":"human"}, "promptSource":"typed"});
    let say = |id: &str, parent: &str, text: &str| {
        claude(
            "assistant",
            id,
            parent,
            json!([{"type":"text", "text":text}]),
            json!({}),
        )
    };
    let mut rows = claude("user", "u", "", json!("run the control"), human);
    let mut parent = "u".to_string();
    let texts = [
        "Ran the vacant-main control at 05:45: result passed, review test failed once".to_string(),
        "Config used token=hunter2-secret, verified".to_string(),
    ]
    .into_iter()
    .chain((0..15).map(|i| format!("reading file {i}")))
    .chain(["now summarising".to_string()]);
    for (i, text) in texts.enumerate() {
        let id = format!("a{i}");
        rows += &say(&id, &parent, &text);
        parent = id;
    }
    let log = tmp.path().join("claims.jsonl");
    fs::write(&log, rows).unwrap();
    let event = json!({"hook_event_name":"SessionStart", "source":"compact", "session_id":"c", "transcript_path":log.to_str().unwrap()});
    let out = handle(&event, "claude", &env(&state, &codex)).unwrap();
    assert!(
        out.contains(
            "Claim in the source (not verified, not evidence): Ran the vacant-main control"
        )
    );
    assert!(out.contains("1 withheld because they may hold a credential"));
    assert!(!out.contains("hunter2"));
    assert!(out.contains("17 before the last reply"));
    assert!(out.contains("now summarising"), "last reply stays");
}
