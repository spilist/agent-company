use super::*;
use serde_json::json;
use std::collections::BTreeSet;

fn valid_entry() -> Value {
    json!({
        "role": "alert",
        "lifetime": {"kind": "first-of", "triggers": [{"kind": "time", "ms": 7000}, {"kind": "next-input"}]},
        "where": "test",
        "disappears": "First of 7 seconds or the next input"
    })
}

fn audit(source: &str) -> Vec<String> {
    let (entries, issues) = validate_catalog(&json!({"known": valid_entry()}));
    assert!(issues.is_empty(), "{issues:?}");
    let mut referenced = BTreeSet::new();
    audit_source(source, "src/Test.svelte", &entries, &mut referenced)
        .into_iter()
        .map(|issue| issue.message)
        .collect()
}

#[test]
fn a_notice_without_a_lifetime_condition_is_rejected() {
    let missing = validate_catalog(
        &json!({"no-lifetime": {"role": "status", "where": "x", "disappears": "never"}}),
    );
    assert!(missing.1.contains(
        &"no-lifetime: lifetime is required; a notice without a lifetime is rejected".to_owned()
    ));
    let valid = valid_entry();
    for (name, lifetime, expected) in [
        (
            "zero-time",
            json!({"kind": "time", "ms": 0}),
            "zero-time: time lifetime needs a positive ms",
        ),
        (
            "bad-kind",
            json!({"kind": "forever"}),
            "bad-kind: lifetime must be cause, next-input, time or first-of",
        ),
        (
            "no-triggers",
            json!({"kind": "first-of", "triggers": [{"kind": "time", "ms": 10}]}),
            "no-triggers: first-of needs at least two triggers",
        ),
    ] {
        let mut entry = valid.clone();
        entry["lifetime"] = lifetime;
        let result = validate_catalog(&json!({ name: entry }));
        assert!(result.1.contains(&expected.to_owned()), "{result:?}");
    }
    for (name, field, value, expected) in [
        (
            "no-disappears",
            "disappears",
            json!("  "),
            "no-disappears: disappears must state the lifetime condition",
        ),
        (
            "no-where",
            "where",
            json!(""),
            "no-where: where must name the display site",
        ),
        (
            "bad-role",
            "role",
            json!("dialog"),
            "bad-role: role must be alert, status or none",
        ),
    ] {
        let mut entry = valid.clone();
        entry[field] = value;
        let result = validate_catalog(&json!({ name: entry }));
        assert!(result.1.contains(&expected.to_owned()), "{result:?}");
    }
    let ok = validate_catalog(&json!({"ok": valid}));
    assert!(ok.1.is_empty());
    assert!(ok.0.contains_key("ok"));
}

#[test]
fn notice_text_roles_and_unknown_ids_outside_notice_are_rejected() {
    let single = |source: &str, needle: &str| {
        let messages = audit(source);
        assert_eq!(messages.len(), 1, "{source}: {messages:?}");
        assert!(messages[0].contains(needle), "{source}: {messages:?}");
    };
    single(
        "<p class=\"muted\">Could not save</p>",
        "must render through <Notice>",
    );
    single("<p>Save failed</p>", "must render through <Notice>");
    single(
        "<p role=\"alert\">Saved</p>",
        "raw role=\"alert\" must be emitted by <Notice>",
    );
    single(
        "<div class=\"warning\">Heads up</div>",
        "notice class \"warning\" must render through <Notice>",
    );
    single(
        "<Notice id=\"unknown\">Nope</Notice>",
        "is not in src/notices.json",
    );
    single("<Notice>Nope</Notice>", "<Notice> needs a static id");
    single(
        "<span data-notice=\"missing\">Nope</span>",
        "data-notice=\"missing\" is not in src/notices.json",
    );
    single(
        "<p>{`${problem}`}</p>",
        "error/notice expression \"problem\" must render through <Notice>",
    );
    assert!(audit("<Notice id=\"known\">Saved</Notice>").is_empty());
    assert!(audit("<p data-label=\"status\">Ready</p>").is_empty());
}

#[test]
fn the_workspace_catalog_has_no_lifetime_less_or_unused_notices() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/src");
    let audit = audit_workspace(&root).expect("read workspace notices");
    assert!(audit.issues.is_empty(), "{:?}", audit.issues);
    assert!(audit.entries.len() > 50);
    assert_eq!(audit.referenced.len(), audit.entries.len());
    for (id, entry) in &audit.entries {
        assert!(!entry.where_.trim().is_empty(), "{id} where");
        assert!(!entry.disappears.trim().is_empty(), "{id} disappears");
    }
}
