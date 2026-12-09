use super::generated::{self, File};
use serde_json::{Value, json};

#[test]
fn generated_conclusion_proposal_and_critique_readings_match_lean() {
    let mut cases = vec![];
    let mut results = vec![];
    for bits in 0..8 {
        let [current, covered, ready] = std::array::from_fn(|i| bits & (1 << i) != 0);
        for file in [
            None,
            Some(File::Missing),
            Some(File::Matching),
            Some(File::Different),
        ] {
            for required in [None, Some(0), Some(1), Some(2)] {
                cases.push(json!({"current":current,"covered":covered,"ready":ready,"file":file.map(|f| format!("{f:?}")),"required":required}));
                results.push(json!({"reading":generated::reading(current, file, covered),"proposal":generated::proposal_label(current, ready),"critique":generated::critique_label(required, ready)}));
            }
        }
    }
    assert_eq!(
        results,
        crate::test_lean::evaluate_operation::<_, Vec<Value>>(
            "journal",
            "publication-reading-eval",
            &cases
        )
    );
}
#[test]
fn generated_publication_decisions_match_lean() {
    let mut cases = vec![];
    let mut results = vec![];
    for bits in 0..32 {
        let [current, previous, covered, authorized, reviewed] =
            std::array::from_fn(|i| bits & (1 << i) != 0);
        for file in [File::Missing, File::Matching, File::Different] {
            cases.push(json!({"current":current,"previous":previous,"covered":covered,"authorized":authorized,"reviewed":reviewed,"file":format!("{file:?}")}));
            results.push(format!(
                "{:?}",
                generated::decide(current, previous, covered, authorized, reviewed, file)
            ));
        }
    }
    assert_eq!(
        results,
        crate::test_lean::evaluate_operation::<_, Vec<String>>(
            "journal",
            "publication-eval",
            &cases
        )
    );
}
