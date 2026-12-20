use super::{Value, array, drill, item_lines, text};
pub(super) fn append(lines: &mut Vec<String>, flow: Option<&Value>) {
    let Some(flow) = flow else { return };
    lines.push(format!(
        "work {} {}",
        text(&flow["summary"]),
        drill(".home.flow")
    ));
    lines.push(text(&flow["queue"]));
    lines.push(text(&flow["seat"]));
    for key in ["alerts", "machines", "requests", "tasks"] {
        item_lines(
            lines,
            array(&flow[key]),
            &format!(".home.flow.{key}"),
            if key == "machines" { 4 } else { 2 },
            |v| format!("{key} {}", text(v)),
        );
    }
    if let Some(more) = flow["requests_more"].as_u64().filter(|n| *n > 0) {
        lines.push(format!(
            "requests more {more} all conversations {}",
            drill(".threads[]")
        ));
    }
}
