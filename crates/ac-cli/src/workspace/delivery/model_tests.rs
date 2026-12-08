use super::generated::{Action, Availability, Facts, Phase, can_start, due, step};
use serde_json::{Value, json};

#[test]
fn generated_delivery_transitions_match_lean_exhaustively() {
    let mut cases = vec![];
    let mut results = vec![];
    for phase in [
        Phase::Pending,
        Phase::Uncertain,
        Phase::Submitted,
        Phase::Received,
        Phase::Stale,
        Phase::Retryable,
    ] {
        for action in [
            Action::Begin,
            Action::Submit,
            Action::Receive,
            Action::Invalidate,
            Action::Retry,
        ] {
            for bits in 0..32 {
                let b = |i| bits & (1 << i) != 0;
                let facts = Facts {
                    identity: b(0),
                    routed: b(1),
                    resolver: b(2),
                    not_submitted: b(3),
                    quiescent: b(4),
                };
                cases.push(json!({"phase":phase,"action":action,"identity":facts.identity,"routed":facts.routed,"resolver":facts.resolver,"not_submitted":facts.not_submitted,"quiescent":facts.quiescent}));
                results.push(serde_json::to_value(step(phase, action, facts)).unwrap());
            }
        }
    }
    assert_eq!(
        results,
        crate::test_lean::evaluate_operation::<_, Vec<Value>>("journal", "delivery-eval", &cases)
    );
}

#[test]
fn generated_batch_exclusion_matches_lean_for_receipt_and_recovery_facts() {
    let mut cases = vec![];
    let mut results = vec![];
    for phase in [
        Phase::Pending,
        Phase::Uncertain,
        Phase::Submitted,
        Phase::Received,
        Phase::Stale,
        Phase::Retryable,
    ] {
        for bits in 0..8 {
            let b = |i| bits & (1 << i) != 0;
            cases.push(json!({"phase":phase,"current":b(0),"received":b(1),"conflict":b(2)}));
            results.push(super::generated::blocks(phase, b(0), b(1), b(2)));
        }
    }
    assert_eq!(
        results,
        crate::test_lean::evaluate_operation::<_, Vec<bool>>(
            "journal",
            "delivery-blocks-eval",
            &cases
        )
    );
}

#[test]
fn generated_native_start_eligibility_matches_lean() {
    let cases = [
        Availability::Idle,
        Availability::Busy,
        Availability::Question,
        Availability::Unavailable,
    ];
    assert_eq!(
        cases.map(can_start).to_vec(),
        crate::test_lean::evaluate_operation::<_, Vec<bool>>(
            "journal",
            "delivery-availability-eval",
            &cases
        )
    );
}

#[test]
fn generated_due_rule_matches_lean() {
    let mut cases = vec![];
    for hold in [0_u64, 1, 600] {
        for age in [0_u64, 1, 599, 600, 601] {
            for direct in [false, true] {
                cases.push((hold, age, direct));
            }
        }
    }
    let inputs: Vec<_> = cases
        .iter()
        .map(|(hold, age, direct)| serde_json::json!({"hold":hold,"age":age,"direct":direct}))
        .collect();
    assert_eq!(
        cases
            .iter()
            .map(|(hold, age, direct)| due(*hold, *age, *direct))
            .collect::<Vec<_>>(),
        crate::test_lean::evaluate_operation::<_, Vec<bool>>(
            "journal",
            "delivery-due-eval",
            &inputs
        )
    );
}

#[test]
fn generated_attempt_reading_matches_lean_for_every_phase_route_and_receipt() {
    let mut cases = vec![];
    let mut results = vec![];
    for phase in [
        Phase::Pending,
        Phase::Uncertain,
        Phase::Submitted,
        Phase::Received,
        Phase::Stale,
        Phase::Retryable,
    ] {
        for bits in 0..4 {
            let b = |i| bits & (1 << i) != 0;
            cases.push(json!({"phase":phase,"current":b(0),"received":b(1)}));
            results.push(json!({"label":super::generated::label(phase, b(0)),"note":super::generated::note(phase, b(0), b(1))}));
        }
    }
    assert_eq!(
        results,
        crate::test_lean::evaluate_operation::<_, Vec<Value>>(
            "journal",
            "delivery-shown-eval",
            &cases
        )
    );
}
