use super::Result;
use crate::workspace::types::View;
use serde_json::{Value, json};

#[derive(Clone, Default)]
pub struct ScreenProgress {
    pub selected: Option<String>,
    pub comment_cursor: Option<i64>,
    pub amendment_cursor: Option<u64>,
    pub pending: bool,
    pub readers: Vec<super::history::Reader>,
    pub uncovered: Vec<String>,
    pub recent: Vec<String>,
}

pub(in crate::workspace) fn comment_cursors(
    comments: &[super::Comment],
    selected: Option<&str>,
) -> Value {
    let mut latest = std::collections::BTreeMap::<&str, i64>::new();
    for row in comments {
        if selected.is_none_or(|thread| thread == row.thread) {
            let value = latest.entry(&row.thread).or_default();
            *value = (*value).max(row.sequence);
        }
    }
    Value::Object(
        latest
            .into_iter()
            .map(|(id, seq)| (id.to_owned(), Value::String(seq.to_string())))
            .collect(),
    )
}

pub(in crate::workspace) fn amendment_cursors(
    comments: &[super::Comment],
    selected: Option<&str>,
    after: u64,
) -> Value {
    let mut latest = std::collections::BTreeMap::<&str, u64>::new();
    for row in comments {
        if let Some(edit) = &row.amended
            && edit.sequence > after
            && selected.is_none_or(|thread| thread == row.thread)
        {
            let value = latest.entry(&row.thread).or_default();
            *value = (*value).max(edit.sequence);
        }
    }
    Value::Object(
        latest
            .into_iter()
            .map(|(id, seq)| (id.to_owned(), Value::String(seq.to_string())))
            .collect(),
    )
}

pub(in crate::workspace) fn screen_value(shown: View, selected: Option<&str>) -> Result<Value> {
    let progress = shown.screen_progress.clone();
    let mut value = serde_json::to_value(&shown)?;
    value["screen"] = serde_json::json!(true);
    value["screen_pending"] = serde_json::json!(progress.as_ref().is_some_and(|row| row.pending));
    if let Some(thread) = selected
        && let Some(progress) = progress
            .as_ref()
            .filter(|row| row.selected.as_deref() == Some(thread))
    {
        value["message_state"] = json!({
            "thread": thread,
            "readers": progress.readers,
            "uncovered": progress.uncovered,
            "recent": progress.recent,
        });
        if let Some(cursor) = progress.comment_cursor {
            value["comment_cursors"] = serde_json::json!({thread: cursor.to_string()});
        }
        if let Some(cursor) = progress.amendment_cursor {
            value["amendment_cursors"] = serde_json::json!({thread: cursor.to_string()});
        }
    }
    if let Some(brief) = value["main_brief"].as_object_mut() {
        let possible = brief.remove("possible_answers");
        let main = brief.remove("main_session");
        brief.clear();
        if let Some(possible) = possible {
            brief.insert("possible_answers".into(), possible);
        }
        if let Some(main) = main {
            brief.insert("main_session".into(), main);
        }
    }
    if let Some(journal) = value["journal"].as_object_mut() {
        journal.remove("entries");
        if let Some(missions) = journal.get("missions").and_then(Value::as_array) {
            journal.insert(
                "missions".into(),
                Value::Array(
                    missions
                        .iter()
                        .map(|mission| {
                            let revisions: Vec<Value> = mission["revisions"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .map(|revision| json!({"title": revision["title"]}))
                                .collect();
                            json!({"id": mission["id"], "revisions": revisions})
                        })
                        .collect(),
                ),
            );
        }
    }
    trim(&mut value, selected);
    Ok(value)
}

fn trim(value: &mut Value, selected: Option<&str>) {
    let mut related: std::collections::BTreeSet<String> =
        selected.map(str::to_owned).into_iter().collect();
    if let Some(selected) = selected {
        for thread in value["threads"].as_array().into_iter().flatten() {
            if thread["id"] == selected
                && thread["target"]["kind"] == "task"
                && let Some(task) = thread["target"]["id"].as_str()
            {
                related.insert(task.to_owned());
            }
        }
        for row in value["interpretations"].as_array().into_iter().flatten() {
            if row["thread"] == selected
                && let Some(object) = row["object"].as_str()
            {
                related.insert(object.to_owned());
            }
            if row["object"] == selected
                && let Some(thread) = row["thread"].as_str()
            {
                related.insert(thread.to_owned());
            }
        }
        for frame in value["frames"].as_array().into_iter().flatten() {
            if frame["thread"] == selected {
                for link in frame["links"].as_array().into_iter().flatten() {
                    if let Some(id) = link["id"].as_str() {
                        related.insert(id.to_owned());
                    }
                }
            }
        }
    }
    if let Some(comments) = value["comments"].as_array_mut() {
        for comment in comments {
            let chosen = selected.is_some_and(|selected| comment["thread"] == selected);
            if !chosen && let Some(row) = comment.as_object_mut() {
                row.insert("preview".into(), Value::Bool(true));
            }
        }
    }
    if let Some(proposals) = value["wiki"]["proposals"].as_array_mut() {
        for proposal in proposals {
            if selected.is_some_and(|selected| proposal["thread"].as_str() == Some(selected)) {
                continue;
            }
            if let Some(row) = proposal.as_object_mut() {
                row.remove("content");
                row.remove("html");
                row.remove("reviews");
                row.remove("decisions");
                row.remove("raised");
            }
        }
    }
    if let Some(publications) = value["wiki"]["publications"].as_array_mut() {
        for publication in publications {
            if selected.is_some_and(|selected| publication["thread"].as_str() == Some(selected)) {
                continue;
            }
            if let Some(row) = publication.as_object_mut()
                && row.get("html").is_some_and(Value::is_null)
            {
                row.remove("html");
            }
        }
    }
    if let Some(questions) = value["questions"].as_array_mut() {
        for question in questions {
            let Some(row) = question.as_object_mut() else {
                continue;
            };
            if row
                .get("state")
                .and_then(Value::as_str)
                .is_some_and(|state| matches!(state, "waiting" | "yours" | "stale"))
            {
                continue;
            }
            let open = row.get("thread").and_then(Value::as_str) == selected;
            for key in ["body", "grounds"] {
                if key == "grounds" && open {
                    continue;
                }
                if let Some(text) = row.get(key).and_then(Value::as_str)
                    && text.chars().count() > 512
                {
                    let mut short: String = text.chars().take(512).collect();
                    short.push('…');
                    row.insert(key.into(), Value::String(short));
                    row.insert(format!("{key}_preview"), Value::Bool(true));
                }
            }
            for (key, marker) in [
                ("body_html", "body_preview"),
                ("grounds_html", "grounds_preview"),
            ] {
                if !(key == "grounds_html" && open)
                    && row.get(key).and_then(Value::as_str).is_some()
                    && (row.get(marker) == Some(&Value::Bool(true))
                        || row
                            .get(key)
                            .and_then(Value::as_str)
                            .is_some_and(|html| html.chars().count() > 512))
                {
                    row.remove(key);
                    row.insert(marker.into(), Value::Bool(true));
                }
            }
        }
    }
    if let Some(wiki) = value["wiki"].as_object_mut() {
        let cap = |decision: &mut Value| {
            let Some(row) = decision.as_object_mut() else {
                return;
            };
            for key in ["question_body", "answer_body"] {
                if let Some(text) = row.get(key).and_then(Value::as_str)
                    && text.chars().count() > 512
                {
                    let mut short: String = text.chars().take(512).collect();
                    short.push('…');
                    row.insert(key.into(), Value::String(short));
                    row.insert(format!("{key}_preview"), Value::Bool(true));
                }
            }
        };
        if let Some(rows) = wiki.get_mut("decisions_made").and_then(Value::as_array_mut) {
            for decision in rows {
                cap(decision);
            }
        }
        for section in ["proposals", "publications"] {
            if let Some(rows) = wiki.get_mut(section).and_then(Value::as_array_mut) {
                for row in rows {
                    let open = section == "publications" && row["thread"].as_str() == selected;
                    if !open
                        && let Some(decision_rows) =
                            row.get_mut("decisions").and_then(Value::as_array_mut)
                    {
                        for decision in decision_rows {
                            cap(decision);
                        }
                    }
                    if section == "proposals" {
                        for (field, marker) in
                            [("content", "content_omitted"), ("html", "html_omitted")]
                        {
                            if row
                                .get(field)
                                .and_then(Value::as_str)
                                .is_some_and(|text| text.len() > 64 * 1024)
                                && let Some(proposal) = row.as_object_mut()
                            {
                                proposal.remove(field);
                                proposal.insert(marker.into(), Value::Bool(true));
                            }
                        }
                    }
                }
            }
        }
    }
    if let Some(replies) = value["owed_replies"].as_array_mut() {
        for reply in replies {
            if let Some(body) = reply.get("body").and_then(Value::as_str)
                && body.chars().count() > 512
            {
                let short: String = body.chars().take(512).collect();
                if let Some(row) = reply.as_object_mut() {
                    row.insert("body".into(), Value::String(short));
                    row.insert("body_preview".into(), Value::Bool(true));
                }
            }
        }
    }
    if let Some(tasks) = value["journal"]["tasks"].as_array_mut() {
        for task in tasks {
            let id = task["id"].as_str().unwrap_or_default().to_owned();
            let mission = task["mission"].as_str().unwrap_or_default().to_owned();
            if selected.is_some_and(|selected| selected == id || selected == mission)
                || related.contains(&id)
            {
                continue;
            }
            if let Some(row) = task.as_object_mut() {
                row.remove("reference");
                row.remove("sorties");
                if let Some(revisions) = row.get_mut("revisions").and_then(Value::as_array_mut)
                    && let Some(last) = revisions.last().cloned()
                {
                    let mut short = serde_json::Map::new();
                    for key in ["revision", "mission_revision", "title"] {
                        if let Some(value) = last.get(key) {
                            short.insert(key.into(), value.clone());
                        }
                    }
                    *revisions = vec![Value::Object(short)];
                }
                if let Some(reports) = row.get_mut("reports").and_then(Value::as_array_mut)
                    && let Some(last) = reports.last().cloned()
                {
                    let mut short = serde_json::Map::new();
                    for key in ["id", "outcome", "actor", "recorded_at", "commit"] {
                        if let Some(value) = last.get(key) {
                            short.insert(key.into(), value.clone());
                        }
                    }
                    if let Some(summary) = last.get("summary").and_then(Value::as_str) {
                        let truncated = summary.chars().count() > 200;
                        let text: String = summary.chars().take(200).collect();
                        short.insert("summary".into(), Value::String(text));
                        if truncated {
                            short.insert("summary_preview".into(), Value::Bool(true));
                        }
                    }
                    *reports = vec![Value::Object(short)];
                }
                if let Some(assessments) = row.get_mut("assessments").and_then(Value::as_array_mut)
                    && let Some(last) = assessments.last().cloned()
                {
                    let mut short = serde_json::Map::new();
                    for key in ["id", "report", "verdict", "consumer", "recorded_at"] {
                        if let Some(value) = last.get(key) {
                            short.insert(key.into(), value.clone());
                        }
                    }
                    if let Some(summary) = last.get("summary").and_then(Value::as_str) {
                        let truncated = summary.chars().count() > 200;
                        let text: String = summary.chars().take(200).collect();
                        short.insert("summary".into(), Value::String(text));
                        if truncated {
                            short.insert("summary_preview".into(), Value::Bool(true));
                        }
                    }
                    *assessments = vec![Value::Object(short)];
                }
            }
        }
    }
    narrow_to_open_work(value, selected);
}

pub(super) fn narrow_to_open_work(value: &mut Value, selected: Option<&str>) {
    let finished: std::collections::BTreeSet<String> = value["threads"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|thread| thread["done"] == true && thread["id"].as_str() != selected)
        .filter_map(|thread| thread["id"].as_str().map(str::to_owned))
        .collect();
    if let Some(comments) = value["comments"].as_array_mut() {
        let mut kept = std::collections::BTreeSet::new();
        let mut last = std::collections::BTreeMap::new();
        let mut said = std::collections::BTreeMap::new();
        for (index, comment) in comments.iter().enumerate() {
            let thread = comment["thread"].as_str().unwrap_or_default();
            if !finished.contains(thread) {
                kept.insert(index);
            } else if comment["actor"] != "controller" {
                if !last.contains_key(thread) {
                    kept.insert(index);
                }
                last.insert(thread.to_owned(), index);
                if comment["actor"] == "commander" {
                    said.insert(thread.to_owned(), index);
                }
            }
        }
        kept.extend(last.into_values().chain(said.into_values()));
        let mut index = 0;
        comments.retain(|_| {
            index += 1;
            kept.contains(&(index - 1))
        });
    }
    let published: std::collections::BTreeSet<String> = value["wiki"]["publications"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| row["proposal"].as_str().map(str::to_owned))
        .collect();
    if let Some(proposals) = value["wiki"]["proposals"].as_array_mut() {
        proposals.retain(|row| {
            !finished.contains(row["thread"].as_str().unwrap_or_default())
                || row["id"].as_str().is_some_and(|id| published.contains(id))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{narrow_to_open_work, trim};
    use serde_json::json;

    #[test]
    fn an_open_conversation_keeps_its_decisions_grounds_and_its_task_whole() {
        let long = "g".repeat(800);
        let question = |id: &str, thread: &str| json!({"id": id, "thread": thread, "state": "answered", "body": "Which day?", "grounds": long, "grounds_html": format!("<p>{long}</p>")});
        let page = |thread: &str| json!({"thread": thread, "decisions": [{"question_body": long, "answer_body": long}]});
        let task = |id: &str| json!({"id": id, "mission": "m", "sorties": [], "reports": [{"id": "r1", "summary": long, "evidence": []}, {"id": "r2", "summary": long, "evidence": []}]});
        let mut value = json!({
            "threads": [{"id": "open", "target": {"kind": "task", "id": "work"}}, {"id": "shut", "target": {"kind": "task", "id": "rest"}}],
            "questions": [question("q1", "open"), question("q2", "shut")],
            "wiki": {"publications": [page("open"), page("shut")]},
            "journal": {"tasks": [task("work"), task("rest")]},
        });
        let whole = value.clone();
        trim(&mut value, Some("open"));
        for part in [
            "/questions/0",
            "/wiki/publications/0/decisions",
            "/journal/tasks/0",
        ] {
            assert_eq!(value.pointer(part), whole.pointer(part), "{part}");
        }
        assert_eq!(value["questions"][1]["grounds_preview"], true);
        assert!(value["questions"][1].get("grounds_html").is_none());
        assert_eq!(
            value["wiki"]["publications"][1]["decisions"][0]["answer_body_preview"],
            true
        );
        assert_eq!(
            value["journal"]["tasks"][1]["reports"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn a_done_conversation_keeps_its_name_last_words_and_commander_line_only() {
        let message = |id: &str, thread: &str, actor: &str| json!({"id": id, "thread": thread, "actor": actor});
        let mut value = json!({
            "threads": [{"id": "open", "done": false}, {"id": "done", "done": true}, {"id": "picked", "done": true}],
            "comments": [
                message("o1", "open", "w"), message("o2", "open", "w"),
                message("d0", "done", "controller"), message("d1", "done", "w"), message("d2", "done", "commander"),
                message("d3", "done", "w"), message("d4", "done", "w"),
                message("p1", "picked", "w"), message("p2", "picked", "w"),
            ],
            "wiki": {
                "publications": [{"proposal": "kept"}],
                "proposals": [{"id": "a", "thread": "open"}, {"id": "b", "thread": "done"}, {"id": "kept", "thread": "done"}],
            },
            "delivery": {"attempts": [{"thread": "open"}, {"thread": "done"}, {"thread": "picked"}]},
            "stats": {"tasks": []},
        });
        narrow_to_open_work(&mut value, Some("picked"));
        let ids = |rows: &serde_json::Value, key: &str| -> Vec<String> {
            rows.as_array()
                .unwrap()
                .iter()
                .map(|row| row[key].as_str().unwrap().to_owned())
                .collect()
        };
        assert_eq!(
            ids(&value["comments"], "id"),
            ["o1", "o2", "d1", "d2", "d4", "p1", "p2"]
        );
        assert_eq!(ids(&value["wiki"]["proposals"], "id"), ["a", "kept"]);
        assert_eq!(
            ids(&value["delivery"]["attempts"], "thread"),
            ["open", "done", "picked"]
        );
        assert_eq!(value["threads"].as_array().unwrap().len(), 3);
        assert!(value.get("stats").is_some());
    }
}
