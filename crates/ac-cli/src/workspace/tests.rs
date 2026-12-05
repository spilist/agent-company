use super::generated::{Action, Facts, allowed};
use serde_json::json;

#[test]
fn generated_authority_matches_lean_for_all_roles_and_assignments() {
    let actions = [
        Action::Register,
        Action::Open,
        Action::Comment,
        Action::Assign,
        Action::Take,
        Action::Report,
        Action::Wait,
        Action::Assess,
        Action::Revise,
        Action::Cancel,
        Action::Acknowledge,
    ];
    let names = [
        "Register",
        "Open",
        "Comment",
        "Assign",
        "Take",
        "Report",
        "Wait",
        "Assess",
        "Revise",
        "Cancel",
        "Acknowledge",
    ];
    let mut cases = vec![];
    let mut results = vec![];
    for (action, name) in actions.into_iter().zip(names) {
        for bits in 0..32 {
            let facts = Facts {
                controller: bits & 1 != 0,
                commander: bits & 2 != 0,
                session: bits & 4 != 0,
                assigned: bits & 8 != 0,
                participant: bits & 16 != 0,
            };
            cases.push(json!({"action":name,"controller":facts.controller,"commander":facts.commander,"session":facts.session,"assigned":facts.assigned,"participant":facts.participant}));
            results.push(allowed(action, facts));
        }
    }
    assert_eq!(
        results,
        crate::test_lean::evaluate_operation::<_, Vec<bool>>("journal", "workspace-eval", &cases)
    );
}
