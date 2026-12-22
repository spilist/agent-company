use super::*;

const ASK: &str = "Tailscale 접근 규칙에 한 줄을 추가해 주세요.";

#[test]
fn one_stop_delivers_the_block_the_owed_reply_and_the_waiting_message() {
    for size in [20, 9_000] {
        let (w, thread, mock) = setup("claude");
        let words = format!("commander-words {}", "x".repeat(size));
        w.apply(
            "words",
            "commander",
            json!({"operation":"comment","thread":thread,"body":words}),
        );
        let path = claude_transcript(&w, "both.jsonl", &[("assistant", ASK)]);
        mock.push(0.9);
        let answer = stop(&w, &path, "claude");
        assert_eq!(answer["decision"], "block", "{answer}");
        let reason = answer["reason"].as_str().unwrap();
        assert!(reason.contains("ac workspace ask"), "{reason}");
        assert!(reason.contains("Reply on the workspace page"), "{reason}");
        assert!(reason.chars().count() <= 10_000, "{}", reason.len());
        assert!(
            reason.contains("delivery delivery-") && reason.contains("message words"),
            "{answer}"
        );
        assert!(
            reason.contains(&words) || reason.contains("too long to type"),
            "{answer}"
        );
        let again = stop(&w, &path, "claude").to_string();
        assert!(
            again.contains("Reply on the workspace page") && !again.contains("delivery delivery-"),
            "{again}"
        );
    }
}

#[test]
fn a_failed_check_still_delivers_the_waiting_message() {
    let (w, _thread, _mock) = setup("claude");
    let broken = w.directory.path().join("not-a-transcript");
    fs::create_dir(&broken).unwrap();
    let answer = stop(&w, &broken, "claude");
    assert!(
        answer["systemMessage"]
            .as_str()
            .unwrap()
            .contains("check skipped"),
        "{answer}"
    );
    let context = answer["hookSpecificOutput"]["additionalContext"].as_str();
    assert!(context.unwrap().contains("First line"), "{answer}");
}
