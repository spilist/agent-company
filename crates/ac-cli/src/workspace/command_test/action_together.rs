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

#[test]
fn an_action_still_blocks_after_the_reply_reminders_are_spent() {
    let (w, thread, mock) = setup("claude");
    super::super::say(&w, "commander", &thread, "followup");
    let path = claude_transcript(&w, "debt.jsonl", &[("assistant", ASK)]);
    mock.push(0.9);
    let answers: Vec<_> = (0..5).map(|_| stop(&w, &path, "claude")).collect();
    for answer in &answers {
        assert_eq!(answer["decision"], "block", "{answer}");
        let reason = answer["reason"].as_str().unwrap();
        assert!(reason.contains("ac workspace ask"), "{answer}");
    }
    assert!(answers[4].to_string().contains("Stop limit reached"));
    assert_eq!(mock.requests().len(), 1);
}

#[test]
fn waiting_messages_are_left_for_later_when_the_answer_has_no_room() {
    let (mut w, _, mock) = setup("claude");
    w.apply(
        "room-for-many",
        "commander",
        json!({"operation":"wip","limit":20,"reason":"Test many open conversations"}),
    );
    for index in 0..14 {
        w.apply(
            &format!("task-{index}"),
            "commander",
            json!({"operation":"open","title":"Work","body":format!("waiting-{index} {}", "x".repeat(500)),
                "requirements":"Done.","session":"worker-a","consumer":"commander"}),
        );
    }
    w.stop();
    w.start();
    let path = claude_transcript(&w, "full.jsonl", &[("assistant", ASK)]);
    mock.push(0.9);
    let first = stop(&w, &path, "claude");
    let reason = first["reason"].as_str().unwrap();
    assert!(reason.chars().count() > 8_000, "{}", reason.len());
    assert!(!reason.contains("delivery delivery-"), "{reason}");
    let later = (0..4)
        .map(|_| stop(&w, &path, "claude"))
        .find(|answer| answer.to_string().contains("delivery delivery-"))
        .expect("the messages arrive once there is room");
    let reason = later["reason"].as_str().unwrap();
    assert!(reason.chars().count() <= 10_000, "{}", reason.len());
}

#[test]
fn a_held_reply_route_is_told_beside_the_block_and_counts_against_its_room() {
    let (mut w, held, mock) = setup("claude");
    super::super::say(&w, "commander", &held, "held-words");
    w.apply(
        "routed",
        "commander",
        json!({"operation":"open","title":"Work","body":format!("routed-words {}", "x".repeat(9_000)),
            "requirements":"Done.","session":"worker-a","consumer":"commander"}),
    );
    w.stop();
    w.start();
    let run = w.directory.path().join("held-run");
    for part in ["pending", "replies/ws-routed-task"] {
        let part = std::path::Path::new("agent-company").join(part);
        let from = w.directory.path().join("run").join(&part);
        super::super::hook_fault::copy_dir(&from, &run.join(&part));
    }
    let path = claude_transcript(&w, "held.jsonl", &[("assistant", ASK)]);
    mock.push(0.9);
    let answer = super::super::said(super::super::hook_for(
        &w,
        "Stop",
        json!({"transcript_path":path}),
        &run,
        "claude",
    ));
    let answer: Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(answer["decision"], "block", "{answer}");
    let reason = answer["reason"].as_str().unwrap();
    assert!(reason.contains("ac workspace ask"), "{reason}");
    assert!(reason.contains("routed-words"), "{reason}");
    assert!(
        reason.contains(&format!("reply gate disabled for {held}")),
        "{reason}"
    );
    assert!(reason.contains("delivery delivery-"), "{reason}");
    assert!(reason.chars().count() <= 10_000, "{}", reason.len());
}
