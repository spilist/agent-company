use super::generated::{self, Action, Facts, Phase, State};
use serde_json::{Value, json};

#[test]
fn generated_transition_matches_lean_for_all_phases_actions_guards_and_token_matches() {
    let mut cases = vec![];
    let mut actual = vec![];
    for phase in [
        Phase::Ready,
        Phase::Running,
        Phase::Waiting,
        Phase::Reported,
        Phase::Accepted,
        Phase::Cancelled,
    ] {
        for action in [
            Action::Claim,
            Action::Report,
            Action::Wait,
            Action::Accept,
            Action::Reject,
            Action::Cancel,
            Action::Revise,
        ] {
            for bits in 0..128 {
                let flags: Vec<bool> = (0..7).map(|i| bits & (1 << i) != 0).collect();
                let facts = Facts {
                    mission: flags[0],
                    owner: flags[1],
                    consumer: flags[2],
                    report: flags[3],
                    evidence: flags[4],
                };
                let revision = 3 + u64::from(flags[5]);
                let generation = 5 + u64::from(flags[6]);
                cases.push(json!({"phase":phase,"action":action,"revision":3,"generation":5,
                    "expected_revision":revision,"expected_generation":generation,"mission":facts.mission,
                    "owner":facts.owner,"consumer":facts.consumer,"report":facts.report,"evidence":facts.evidence}));
                let result = generated::transition(
                    State {
                        phase,
                        revision: 3,
                        generation: 5,
                    },
                    action,
                    revision,
                    generation,
                    facts,
                );
                actual.push(
                    result
                        .map(|next| serde_json::to_value(next.state).unwrap())
                        .unwrap_or(Value::Null),
                );
            }
        }
    }
    assert_eq!(
        actual,
        crate::test_lean::evaluate::<_, Vec<Value>>("journal", &cases)
    );
    assert!(
        generated::transition(
            State {
                phase: Phase::Ready,
                revision: 1,
                generation: u64::MAX
            },
            Action::Claim,
            1,
            u64::MAX,
            Facts {
                mission: true,
                ..Facts::default()
            }
        )
        .is_err()
    );
}
