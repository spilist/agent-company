#[test]
fn provider_kind_matches_lean_for_boundaries_and_all_ascii_pairs() {
    let mut cases: Vec<String> = vec![
        "".into(),
        "a".into(),
        "muse".into(),
        "future-cli2".into(),
        "a--b".into(),
        "a-".into(),
        "A".into(),
        "a/b".into(),
        "한".into(),
        "a".repeat(64),
        "a".repeat(65),
    ];
    for a in 0u8..=127 {
        for b in 0u8..=127 {
            cases.push(String::from_utf8(vec![a, b]).unwrap());
        }
    }
    let expected: Vec<bool> = cases
        .iter()
        .map(|s| super::provider::generated::provider_kind(s))
        .collect();
    assert_eq!(
        expected,
        crate::test_lean::evaluate_operation::<_, Vec<bool>>("journal", "provider-eval", &cases)
    );
}
