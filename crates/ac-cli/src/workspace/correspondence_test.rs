use super::*;

#[test]
fn every_translated_rule_matches_its_lean_definition_on_every_sample() {
    crate::test_lean::compare(
        "journal",
        &[
            ("journal", crate::journal::generated::rule),
            ("origin", source_inventory::generated::rule),
            ("board", board::generated::rule),
            ("delivery", delivery::generated::rule),
            ("wiki", wiki::generated::rule),
            ("worker", worker::generated::rule),
            ("landing", landing::generated::rule),
            ("rotation", worker::rotation_generated::rule),
            ("workspace", generated::rule),
            ("promise", promise_generated::rule),
            ("compose", drafts::generated::rule),
            ("repository", repositories::generated::rule),
        ],
    );
}
