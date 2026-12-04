use super::{Violation, choice, nonempty_text, read, texts};
use serde_json::Value;

#[rustfmt::skip]
pub fn check(doc: &Value) -> Vec<Violation> {
    let mut errors = Vec::new();
    if !choice(read(doc, &["status"]), &["proposed", "accepted", "rejected", "superseded"]) {
        errors.push(Violation::new("adr.status", "status must be one of: proposed, accepted, rejected, superseded."));
    }
    if !texts(read(doc, &["sources"]), 0) {
        errors.push(Violation::new("adr.sources", "sources must be a list of nonblank strings."));
    }
    if choice(read(doc, &["status"]), &["accepted"]) && !nonempty_text(read(doc, &["decided_on"])) {
        errors.push(Violation::new("adr.date", "decided_on must contain nonblank text."));
    }
    if choice(read(doc, &["status"]), &["accepted"]) && !texts(read(doc, &["sources"]), 1) {
        errors.push(Violation::new("adr.accepted-sources", "sources must be a nonempty list of nonblank strings."));
    }
    errors
}
