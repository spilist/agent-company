use super::*;
use serde_json::json;

#[test]
fn projection_matches_lean_for_every_endpoint_and_selected_subset() {
    let mut cases = Vec::new();
    let mut actual = Vec::new();
    for bits in 0..16 {
        let selected: Vec<String> = ["a", "b", "c", "d"]
            .iter()
            .enumerate()
            .filter(|(i, _)| bits & (1 << i) != 0)
            .map(|(_, id)| (*id).into())
            .collect();
        for source in ["a", "b", "c", "d", "missing", ""] {
            for target in ["a", "b", "c", "d", "missing", ""] {
                cases.push(json!({"selected":selected,"source":source,"target":target}));
                actual.push(generated::visible(&selected, source, target));
            }
        }
    }
    assert_eq!(
        actual,
        crate::test_lean::evaluate::<_, Vec<bool>>("company", &cases)
    );
}
