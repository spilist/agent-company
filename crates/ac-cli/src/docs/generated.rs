use super::{Violation, choice, natural, nonempty_text, read, texts};
use serde_json::Value;

#[rustfmt::skip]
pub fn check(doc: &Value) -> Vec<Violation> {
    let mut errors = Vec::new();
    if !choice(read(doc, &["schema"]), &["ac.document/v1"]) {
        errors.push(Violation::new("doc.schema", "schema에는 다음 값 중 하나를 기록해야 한다: ac.document/v1."));
    }
    if !nonempty_text(read(doc, &["id"])) {
        errors.push(Violation::new("doc.id", "id에는 공백이 아닌 문자열을 기록해야 한다."));
    }
    if !choice(read(doc, &["kind"]), &["decision", "guide", "principle", "plan", "reference"]) {
        errors.push(Violation::new("doc.kind", "kind에는 다음 값 중 하나를 기록해야 한다: decision, guide, principle, plan, reference."));
    }
    if !nonempty_text(read(doc, &["title"])) {
        errors.push(Violation::new("doc.title", "title에는 공백이 아닌 문자열을 기록해야 한다."));
    }
    if !natural(read(doc, &["revision"]), 1, 18446744073709551615) {
        errors.push(Violation::new("doc.revision", "revision에는 1 이상 18446744073709551615 이하의 정수를 기록해야 한다."));
    }
    if !texts(read(doc, &["sources"]), 0) {
        errors.push(Violation::new("doc.sources", "sources에는 공백이 아닌 문자열로 된 목록을 기록해야 한다. 최소 항목 수: 0."));
    }
    if choice(read(doc, &["kind"]), &["decision"]) && !choice(read(doc, &["decision", "status"]), &["proposed", "accepted", "rejected", "superseded"]) {
        errors.push(Violation::new("decision.status", "decision.status에는 다음 값 중 하나를 기록해야 한다: proposed, accepted, rejected, superseded."));
    }
    if choice(read(doc, &["kind"]), &["decision"]) && choice(read(doc, &["decision", "status"]), &["accepted"]) && !nonempty_text(read(doc, &["decision", "decided_on"])) {
        errors.push(Violation::new("decision.date", "decision.decided_on에는 공백이 아닌 문자열을 기록해야 한다."));
    }
    if choice(read(doc, &["kind"]), &["decision"]) && !texts(read(doc, &["decision", "supersedes"]), 0) {
        errors.push(Violation::new("decision.supersedes", "decision.supersedes에는 공백이 아닌 문자열로 된 목록을 기록해야 한다. 최소 항목 수: 0."));
    }
    if choice(read(doc, &["kind"]), &["decision"]) && choice(read(doc, &["decision", "status"]), &["accepted"]) && !texts(read(doc, &["sources"]), 1) {
        errors.push(Violation::new("decision.accepted-sources", "sources에는 공백이 아닌 문자열로 된 목록을 기록해야 한다. 최소 항목 수: 1."));
    }
    errors
}
