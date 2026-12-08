use super::generated;
use serde_json::{Value, json};

#[test]
fn generated_selection_and_range_predicates_match_lean_at_numeric_boundaries() {
    let mut cases = Vec::new();
    let mut expected = Vec::new();
    for selected in [false, true] {
        for matches in [false, true] {
            cases.push(json!({"check": "head", "selected": selected, "expected": matches}));
            expected.push(json!(format!(
                "{:?}",
                generated::classify_head(selected, matches)
            )));
        }
    }
    for start in [0, 1, 2, u64::MAX - 1, u64::MAX] {
        for stop in [0, 1, 2, u64::MAX - 1, u64::MAX] {
            cases.push(json!({"check": "retained", "ordinal": start, "stop": stop}));
            expected.push(json!(generated::before_cut(start, stop)));
            for available in [0, 1, 2, u64::MAX - 1, u64::MAX] {
                cases.push(
                    json!({"check": "range", "start": start, "stop": stop, "available": available}),
                );
                expected.push(json!(generated::valid_range(start, stop, available)));
            }
        }
    }
    assert_eq!(
        crate::test_lean::evaluate::<_, Vec<Value>>("conversations", &cases),
        expected
    );
}
