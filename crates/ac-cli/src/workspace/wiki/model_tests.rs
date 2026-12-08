use super::generated::{self, File};
use serde_json::json;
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
