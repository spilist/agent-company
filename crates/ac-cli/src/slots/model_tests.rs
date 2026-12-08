use super::generated;
use serde_json::{Value, json};

/// The claim rules are proved in Lean; this only checks that the emitted Rust text says the same.
#[test]
fn emitted_slot_rules_match_lean() {
    let flags: Vec<_> = (0..8)
        .map(|bits| (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0))
        .collect();
    let mut lists = vec![vec![]];
    for first in &flags {
        lists.push(vec![*first]);
        for second in &flags {
            lists.push(vec![*first, *second]);
            for third in &flags {
                lists.push(vec![*first, *second, *third]);
            }
        }
    }
    let mut cases = vec![];
    let mut results = vec![];
    for (number, slots) in (0u64..).zip(&lists) {
        let (deadline, now, amount) = (number % 5, number % 3 + 1, number % 27);
        cases.push(json!({"slots": slots, "deadline": deadline, "now": now, "amount": amount}));
        results.push(json!({
            "choose": generated::choose(slots),
            "lapsed": generated::lapsed(deadline, now),
            "renewed": generated::renewed(deadline, now, amount),
            "count": generated::valid_count(amount),
            "hours": generated::valid_hours(amount),
            "overgrown": generated::overgrown(deadline, amount),
        }));
    }
    assert_eq!(
        results,
        crate::test_lean::evaluate_operation::<_, Vec<Value>>("slots", "slots-eval", &cases)
    );
}
