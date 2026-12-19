use super::{TEXT_CAP, array, drill, item_lines, text};
use serde_json::Value;

pub(super) fn append(lines: &mut Vec<String>, view: &Value) {
    let findings = array(&view["promise_findings"]);
    let open_findings: Vec<Value> = findings
        .iter()
        .filter(|f| f["status"].as_str() == Some("open"))
        .cloned()
        .collect();
    lines.push(format!(
        "promise findings {} {}",
        open_findings.len(),
        drill(".promise_findings[] | select(.status == \"open\")")
    ));
    item_lines(
        lines,
        &open_findings,
        ".promise_findings[] | select(.status == \"open\")",
        TEXT_CAP,
        |f| {
            format!(
                "finding {} thread {} probability {} evaluator {} source {} command {} utterance {}",
                text(&f["id"]),
                text(&f["thread"]),
                f["probability"].as_f64().unwrap_or(0.0),
                text(&f["evaluator"]),
                text(&f["source_text"]),
                text(&f["command"]),
                text(&f["utterance_text"])
            )
        },
    );
}
