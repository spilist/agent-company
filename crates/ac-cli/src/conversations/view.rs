use super::Conversation;
use serde_json::json;

pub fn markdown(conversation: &Conversation) -> String {
    let mut output = "Preserved conversation rendered from SQLite; edits to this view do not change the original.\n\n".to_owned();
    output.push_str(&fenced(
        "json",
        &serde_json::to_string_pretty(&json!({
            "session": conversation.session,
            "head": conversation.head,
            "view": conversation.view,
            "total_events": conversation.total_events,
            "first_event": conversation.first_event,
            "shown_events": conversation.entries.len()
        }))
        .expect("serializable view metadata"),
    ));
    for (offset, entry) in conversation.entries.iter().enumerate() {
        output.push_str(&format!(
            "## Event {}\n\n",
            conversation.first_event + offset
        ));
        output.push_str(&fenced(
            "json",
            &serde_json::to_string_pretty(&json!({
                "id": entry.event.id,
                "timestamp": entry.event.timestamp,
                "role": entry.event.role,
                "origin": entry.event.origin,
                "kind": entry.event.kind,
                "selected": entry.selected,
                "sources": entry.sources,
            }))
            .expect("serializable event metadata"),
        ));
        for part in &entry.event.content {
            match part.get("text").and_then(|text| text.as_str()) {
                Some(text) => output.push_str(&fenced("text", text)),
                None => output.push_str(&fenced(
                    "json",
                    &serde_json::to_string_pretty(part).expect("serializable content"),
                )),
            }
        }
    }
    output
}

pub(super) fn fenced(language: &str, text: &str) -> String {
    let longest = text
        .split(|character| character != '`')
        .map(str::len)
        .max()
        .unwrap_or(0);
    let fence = "`".repeat((longest + 1).max(3));
    format!("{fence}{language}\n{text}\n{fence}\n\n")
}
