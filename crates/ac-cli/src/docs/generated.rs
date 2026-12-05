use super::{Violation, choice, nonempty_text, read, texts};
use serde_json::Value;

#[rustfmt::skip]
pub fn check(doc: &Value) -> Vec<Violation> {
    let mut errors = Vec::new();
    if !choice(read(doc, &["status"]), &["proposed", "accepted", "rejected", "superseded"]) {
        errors.push(Violation::new("adr.status", "status must be one of: proposed, accepted, rejected, superseded. Choose the decision's actual review state. See docs/Documentation.md#metadata-and-links."));
    }
    if !texts(read(doc, &["sources"]), 0) {
        errors.push(Violation::new("adr.sources", "sources must be a list of nonblank strings. Write source references as YAML list items. See docs/Documentation.md#metadata-and-links."));
    }
    if choice(read(doc, &["status"]), &["accepted"]) && !nonempty_text(read(doc, &["decided_on"])) {
        errors.push(Violation::new("adr.date", "decided_on must contain nonblank text. Record the decision date as a quoted string. See docs/Documentation.md#metadata-and-links."));
    }
    if choice(read(doc, &["status"]), &["accepted"]) && !texts(read(doc, &["sources"]), 1) {
        errors.push(Violation::new("adr.accepted-sources", "sources must be a nonempty list of nonblank strings. Link the discussion or evidence supporting this accepted decision. See docs/Documentation.md#metadata-and-links."));
    }
    errors
}
