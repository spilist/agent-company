use serde_json::Value;

#[derive(Clone, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct ScalarChange {
    pub(super) marker: String,
    pub(super) old: String,
    pub(super) new: String,
    pub(super) old_rule: Option<String>,
    pub(super) new_rule: Option<String>,
}

pub(super) fn rendered_list(values: &[Value]) -> Option<(String, String)> {
    if values.is_empty() {
        return None;
    }
    let mut quoted = Vec::with_capacity(values.len());
    let mut plain = Vec::with_capacity(values.len());
    for value in values {
        match value {
            Value::String(value) => {
                quoted.push(serde_json::to_string(value).ok()?);
                plain.push(value.clone());
            }
            Value::Number(value) => {
                quoted.push(value.to_string());
                plain.push(value.to_string());
            }
            Value::Bool(value) => {
                quoted.push(value.to_string());
                plain.push(value.to_string());
            }
            _ => return None,
        }
    }
    Some((quoted.join(", "), plain.join(", ")))
}

pub(super) fn add_scalar(
    marker: &str,
    old: &str,
    new: &str,
    old_rule: Option<&str>,
    new_rule: Option<&str>,
    changes: &mut Vec<ScalarChange>,
) {
    if !old.is_empty() || !new.is_empty() {
        changes.push(ScalarChange {
            marker: format!("{marker}\u{1}"),
            old: old.to_owned(),
            new: new.to_owned(),
            old_rule: old_rule.map(str::to_owned),
            new_rule: new_rule.map(str::to_owned),
        });
    }
}
