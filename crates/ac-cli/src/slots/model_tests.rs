use super::generated;
use serde_json::{Value, json};

#[test]
fn emitted_slot_rules_match_lean() {
    let mut cases = vec![];
    let mut results = vec![];
    for number in 0u64..64 {
        let held: Vec<_> = (0..number % 5).map(|bit| number >> bit & 1 == 0).collect();
        let (megabytes, amount) = (number % 7, number % 19);
        cases.push(json!({"held": held, "megabytes": megabytes, "amount": amount}));
        results.push(json!({
            "choose": generated::choose(&held),
            "count": generated::valid_count(amount),
            "overgrown": generated::overgrown(megabytes, amount),
        }));
    }
    assert_eq!(
        results,
        crate::test_lean::evaluate_operation::<_, Vec<Value>>("slots", "slots-eval", &cases)
    );
}
