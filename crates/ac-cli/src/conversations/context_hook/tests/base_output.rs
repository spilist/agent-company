#[path = "earlier_claims.rs"]
mod earlier_claims;

use super::*;

#[test]
fn the_hook_shows_a_row_exactly_when_an_import_would_archive_it() {
    let tmp = tempdir().unwrap();
    let (state, codex) = (tmp.path().join("state"), tmp.path().join("codex"));
    let human = json!({"origin":{"kind":"human"}, "promptSource":"typed"});
    let side = json!({"origin":{"kind":"human"}, "promptSource":"typed", "isSidechain":true});
    let queued = json!({"type":"attachment", "uuid":"q2", "parentUuid":"q1", "attachment":{"type":"queued_command", "commandMode":"prompt", "prompt":"queued while busy", "origin":{"kind":"human"}}});
    let reply = |text: &str| json!([{"type":"text", "text":text}]);
    let failed = json!({"isApiErrorMessage":true});
    let rows = claude("user", "q1", "", json!("first prompt"), human) + &queued.to_string() + "\n";
    let rows = rows + &claude("user", "side", "q2", json!("sidechain prompt"), side);
    let rows = rows + &claude("assistant", "q3", "side", reply("real reply"), json!({}));
    let transcript = tmp.path().join("queued.jsonl");
    fs::write(
        &transcript,
        rows + &claude("assistant", "q4", "q3", reply("API error"), failed),
    )
    .unwrap();
    let said = |text: &str, channel: &str| {
        json!({"type":"response_item", "payload":{"type":"message", "role":"assistant", "channel":channel, "content":[{"type":"output_text", "text":text}]}}).to_string() + "\n"
    };
    let rollout = tmp.path().join("analysis.jsonl");
    let rows = input("analysis task", "user") + &said("final words", "final");
    let phase =
        said("private phase", "final").replace("\"role\"", "\"phase\":\"analysis\",\"role\"");
    let rows = rows + &said("private reasoning", "analysis") + &phase;
    fs::write(&rollout, rows).unwrap();
    let _db = bind(&codex, &rollout);
    let env = env(&state, &codex);
    let shown = |out: String| out.lines().skip(3).collect::<Vec<_>>().join("\n");
    let event = |kind: &str| json!({"hook_event_name":kind, "source":"compact", "session_id":"queued", "transcript_path":transcript.to_str().unwrap(), "prompt":"queued while busy"});
    handle(&event("UserPromptSubmit"), "claude", &env).unwrap();
    let person = "Source input (native user provenance; human authorship and selection unverified)";
    let last = "Last assistant message in the source (an agent's unverified claim; check it against the repository)";
    let expected =
        format!("{person}: first prompt\n{person}: queued while busy\n{last}: real reply");
    assert_eq!(
        shown(handle(&event("SessionStart"), "claude", &env).unwrap()),
        expected
    );
    let expected = format!("{person}: analysis task\n{last}: final words");
    assert_eq!(shown(start("codex", "s", "resume", &env)), expected);
    let other = json!({"hook_event_name":"SessionStart", "source":"other"});
    let fresh = state.join("fresh");
    let unused = super::env(&fresh, &codex);
    assert_eq!(handle(&other, "claude", &unused).unwrap(), "{}\n");
    assert!(!fresh.exists());
    let unfilled = json!({"hook_event_name":"UserPromptSubmit", "session_id":"x"});
    assert_eq!(
        handle(&unfilled, "codex", &unused).unwrap_err().to_string(),
        "missing prompt"
    );
    assert!(fresh.join(STORE).exists());
}
