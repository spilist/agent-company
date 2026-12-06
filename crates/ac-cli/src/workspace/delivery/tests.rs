use super::generated::{Action, Availability, Facts, Phase, can_start, step};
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
