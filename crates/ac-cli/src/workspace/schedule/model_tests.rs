use super::generated;
use serde_json::{Value, json};

/// The schedule rules are proved in Lean; this only checks that the emitted Rust says the same.
#[test]
fn emitted_schedule_rules_match_lean() {
    let mut cases = vec![];
    let mut results = vec![];
    for bits in 0..60u64 {
        let now = 1_700_000_000 + bits * 997;
        let next = 1_700_000_000 + bits * 389;
        let dangling = bits % 2 == 0;
        let interval = [60, 300, 3600, 86400, 1][bits as usize % 5];
        cases.push(json!({"now":now,"next":next,"dangling":dangling,"interval":interval,"device":"retro","due_at":"2026-12-11T09:00:00Z"}));
        results.push(json!({
            "due": generated::due(now, next),
            "start": generated::should_start(generated::due(now, next), dangling),
            "uncertain": generated::uncertain(dangling),
            "next": generated::next_due(now, interval),
        }));
    }
    assert_eq!(
        results,
        crate::test_lean::evaluate_operation::<_, Vec<Value>>(
            "workspace/schedule",
            "schedule-eval",
            &cases
        )
    );
}
