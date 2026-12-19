use super::{ID_RE, Lifetime, NoticeEntry, Trigger, blank, positive_ms};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub fn validate_catalog(raw: &Value) -> (BTreeMap<String, NoticeEntry>, Vec<String>) {
    let mut entries = BTreeMap::new();
    let mut issues = Vec::new();
    let Some(object) = raw.as_object() else {
        issues.push("catalog must be an object keyed by notice id".into());
        return (entries, issues);
    };
    for (id, value) in object {
        let before = issues.len();
        if !ID_RE.is_match(id) {
            issues.push(format!("{id}: id must be lowercase ascii with hyphens"));
        }
        let Some(entry) = value.as_object() else {
            issues.push(format!("{id}: entry must be an object"));
            continue;
        };
        if !matches!(
            entry.get("role").and_then(Value::as_str),
            Some("alert" | "status" | "none")
        ) {
            issues.push(format!("{id}: role must be alert, status or none"));
        }
        if blank(entry.get("where")) {
            issues.push(format!("{id}: where must name the display site"));
        }
        if blank(entry.get("disappears")) {
            issues.push(format!(
                "{id}: disappears must state the lifetime condition"
            ));
        }
        let lifetime = match entry.get("lifetime") {
            Some(Value::Object(life)) => match life.get("kind").and_then(Value::as_str) {
                Some("cause") => Some(Lifetime::Cause),
                Some("next-input") => Some(Lifetime::NextInput),
                Some("time") => {
                    let ms = positive_ms(life.get("ms"));
                    if ms.is_none() {
                        issues.push(format!("{id}: time lifetime needs a positive ms"));
                    }
                    ms.map(Lifetime::Time)
                }
                Some("first-of") => {
                    let mut triggers = Vec::new();
                    let mut valid = false;
                    match life.get("triggers").and_then(Value::as_array) {
                        Some(items) if items.len() >= 2 => {
                            valid = true;
                            let mut kinds = BTreeSet::new();
                            for item in items {
                                let Some(trigger) = item.as_object() else {
                                    issues
                                        .push(format!("{id}: first-of trigger must be an object"));
                                    valid = false;
                                    continue;
                                };
                                let kind = trigger
                                    .get("kind")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_owned();
                                if !matches!(kind.as_str(), "time" | "next-input") {
                                    issues.push(format!("{id}: unknown first-of trigger {kind}"));
                                    valid = false;
                                    continue;
                                }
                                if !kinds.insert(kind.clone()) {
                                    issues.push(format!("{id}: duplicate first-of trigger {kind}"));
                                    valid = false;
                                }
                                if kind == "time" {
                                    let ms = positive_ms(trigger.get("ms"));
                                    if ms.is_none() {
                                        issues.push(format!(
                                            "{id}: time trigger needs a positive ms"
                                        ));
                                        valid = false;
                                    }
                                    triggers.push(Trigger { kind, ms });
                                } else {
                                    triggers.push(Trigger { kind, ms: None });
                                }
                            }
                        }
                        _ => issues.push(format!("{id}: first-of needs at least two triggers")),
                    }
                    valid.then_some(Lifetime::FirstOf(triggers))
                }
                _ => {
                    issues.push(format!(
                        "{id}: lifetime must be cause, next-input, time or first-of"
                    ));
                    None
                }
            },
            _ => {
                issues.push(format!(
                    "{id}: lifetime is required; a notice without a lifetime is rejected"
                ));
                None
            }
        };
        if issues.len() == before {
            entries.insert(
                id.clone(),
                NoticeEntry {
                    role: entry
                        .get("role")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    lifetime: lifetime.expect("valid lifetime"),
                    where_: entry
                        .get("where")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    disappears: entry
                        .get("disappears")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                },
            );
        }
    }
    (entries, issues)
}
