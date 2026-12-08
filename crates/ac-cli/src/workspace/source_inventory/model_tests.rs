use super::generated;
use serde_json::{Value, json};

#[test]
fn source_origin_decisions_match_the_lean_contract() {
    let mut cases = Vec::new();
    let mut actual = Vec::new();
    for human in [false, true] {
        for internal in [false, true] {
            cases.push(json!({"human":human,"internal":internal}));
            actual.push(json!({"origin":generated::classify(human, internal),
                "permitted":generated::permits_human_source(human, internal)}));
        }
    }
    let expected: Vec<Value> =
        crate::test_lean::evaluate_operation("journal", "source-origin-eval", &cases);
    assert_eq!(actual, expected);
    assert_eq!(actual[1]["origin"], "internal");
    assert_eq!(actual[2]["permitted"], true);
    assert_eq!(actual[3]["origin"], "conflict");
    assert_eq!(actual[3]["permitted"], false);
}
