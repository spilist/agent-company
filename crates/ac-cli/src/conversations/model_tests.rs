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

/// The store action is proved in Lean; this only checks that the emitted Rust text says the same.
#[test]
fn generated_store_action_matches_lean_at_length_boundaries() {
    let mut cases = Vec::new();
    let mut expected = Vec::new();
    let lengths = [0, 1, 2, u64::MAX - 1, u64::MAX];
    for bits in 0..16 {
        let (recorded, present, agrees, tail) =
            (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0, bits & 8 != 0);
        for stored in lengths {
            for incoming in lengths {
                for available in lengths {
                    cases.push(
                        json!({"check": "store", "recorded": recorded, "present": present,
                        "stored": stored, "incoming": incoming, "agrees": agrees,
                        "available": available, "tail": tail}),
                    );
                    let past = generated::past_of(available, stored, tail);
                    let action =
                        generated::store_action(recorded, present, stored, incoming, agrees, past);
                    expected.push(json!({
                        "past": format!("{past:?}"),
                        "action": format!("{action:?}"),
                        "holds": generated::holds(stored, incoming, agrees),
                    }));
                }
            }
        }
    }
    assert_eq!(
        crate::test_lean::evaluate::<_, Vec<Value>>("conversations", &cases),
        expected
    );
}

#[test]
fn generated_rebuild_choice_matches_lean() {
    let originals = [(0u64, true), (3, false), (3, true), (7, true), (9, false)];
    let mut cases = vec![json!({"check": "rebuild", "originals": []})];
    let mut expected = vec![json!(generated::rebuild_from(&[]))];
    for first in originals {
        for second in originals {
            for third in originals {
                let list = [first, second, third];
                cases.push(json!({"check": "rebuild", "originals": list}));
                expected.push(json!(generated::rebuild_from(&list)));
                cases.push(json!({"check": "rebuild", "originals": [first]}));
                expected.push(json!(generated::rebuild_from(&[first])));
            }
        }
    }
    assert_eq!(
        crate::test_lean::evaluate::<_, Vec<Value>>("conversations", &cases),
        expected
    );
}
