use super::Result;
use crate::workspace::types::View;
use serde_json::{Value, json};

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
    let mut related: std::collections::BTreeSet<String> =
        selected.map(str::to_owned).into_iter().collect();
    if let Some(selected) = selected {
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
            for key in ["body", "grounds"] {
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
                if row.get(key).and_then(Value::as_str).is_some()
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
                    if let Some(decision_rows) =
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
    narrow_to_open_work(&mut value, selected);
    Ok(value)
}

/// Narrows a screen answer to one board: the rows of that board's conversations
/// and of the selected one, and nothing of the rest of the history. Unanswered
/// decisions stay whatever their conversation, since the phone's first screen
/// shows them. The answer says which board it covers, so the page never takes it
/// for the whole board.
pub(in crate::workspace) fn scope_value(value: &mut Value, scope: &str, selected: Option<&str>) {
    use std::collections::BTreeSet;
    let board = value["boards"]["list"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|board| board["key"] == scope)
        .cloned();
    let mut shown: BTreeSet<String> = board
        .iter()
        .flat_map(|board| board["threads"].as_array().cloned().unwrap_or_default())
        .filter_map(|id| id.as_str().map(str::to_owned))
        .collect();
    shown.extend(selected.map(str::to_owned));
    let mission = scope.strip_prefix("mission:");
    let goals: BTreeSet<String> = board
        .iter()
        .flat_map(|board| board["goals"].as_array().cloned().unwrap_or_default())
        .filter_map(|id| id.as_str().map(str::to_owned))
        .chain(mission.map(str::to_owned))
        .collect();
    // Conversations that need the viewer or hold an unanswered decision keep their
    // row anywhere, so the badges, counts and decision cards stay whole.
    let unanswered = |row: &Value| {
        row["state"]
            .as_str()
            .is_some_and(|state| matches!(state, "waiting" | "yours" | "stale"))
    };
    let asked: BTreeSet<String> = value["questions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| unanswered(row))
        .filter_map(|row| row["thread"].as_str().map(str::to_owned))
        .collect();
    let attention = |thread: &Value| {
        thread["status"]["needs_me"] == true
            || thread["status"]["also_needs_me"] == true
            || thread["id"].as_str().is_some_and(|id| asked.contains(id))
    };
    let within = |row: &Value, key: &str| row[key].as_str().is_some_and(|id| shown.contains(id));
    let keep = |value: &mut Value, keep: &dyn Fn(&Value) -> bool| {
        if let Some(rows) = value.as_array_mut() {
            rows.retain(|row| keep(row));
        }
    };
    let tasks: BTreeSet<String> = value["threads"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|thread| within(thread, "id") && thread["target"]["kind"] == "task")
        .filter_map(|thread| thread["target"]["id"].as_str().map(str::to_owned))
        .collect();
    keep(&mut value["threads"], &|row| {
        within(row, "id") || attention(row)
    });
    // Other boards list only the conversations kept for attention, so their badges stay right.
    let rows: BTreeSet<String> = value["threads"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| row["id"].as_str().map(str::to_owned))
        .collect();
    for other in value["boards"]["list"].as_array_mut().into_iter().flatten() {
        if other["key"] != scope {
            keep(&mut other["threads"], &|id| {
                id.as_str().is_some_and(|id| rows.contains(id))
            });
        }
    }
    keep(&mut value["comments"], &|row| within(row, "thread"));
    let comments: BTreeSet<String> = value["comments"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| row["id"].as_str().map(str::to_owned))
        .collect();
    keep(&mut value["delivery"]["attempts"], &|row| {
        within(row, "thread")
    });
    keep(&mut value["delivery"]["pending"], &|row| {
        within(row, "thread")
    });
    if let Some(prior) = value["delivery"]["prior_main"].as_object_mut() {
        prior.retain(|comment, _| comments.contains(comment));
    }
    keep(&mut value["questions"], &|row| {
        within(row, "thread") || unanswered(row)
    });
    for section in ["proposals", "owed", "decisions_made"] {
        keep(&mut value["wiki"][section], &|row| within(row, "thread"));
    }
    keep(&mut value["wiki"]["report_reviews"], &|row| {
        row["task"]
            .as_str()
            .is_some_and(|task| tasks.contains(task))
    });
    keep(&mut value["frames"], &|row| within(row, "thread"));
    keep(&mut value["interpretations"], &|row| {
        within(row, "thread") || within(row, "object")
    });
    keep(&mut value["journal"]["tasks"], &|row| {
        row["id"].as_str().is_some_and(|id| tasks.contains(id))
            || row["mission"].as_str().is_some_and(|id| goals.contains(id))
    });
    if let Some(rows) = value["goals"].as_array_mut() {
        for goal in rows {
            if !goal["mission"]
                .as_str()
                .is_some_and(|id| goals.contains(id))
                && let Some(work) = goal.get_mut("work").and_then(Value::as_array_mut)
            {
                work.clear();
            }
        }
    }
    if let Some(row) = value.as_object_mut() {
        row.remove("stats");
        row.remove("terminal");
        row.insert("grants".into(), Value::Array(vec![]));
        row.insert("scope".into(), Value::String(scope.to_owned()));
    }
    finished_detail(value, selected);
}

/// Within a board, finished work keeps what its card draws: a folded task
/// conversation keeps its last words and the commander's last line, delivery keeps
/// the attempts that carried a shown message plus each receiver's latest, accepted
/// or cancelled work keeps the start of each condition, and settled decisions keep
/// their text without the bases an answer would need. Opening the conversation
/// reads it whole through its cursor, as before; the selected conversation and its
/// work keep everything.
fn finished_detail(value: &mut Value, selected: Option<&str>) {
    use std::collections::{BTreeMap, BTreeSet};
    let chosen = |thread: &Value| selected.is_some_and(|id| thread == id);
    let picked: Option<String> = value["threads"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|thread| chosen(&thread["id"]) && thread["target"]["kind"] == "task")
        .and_then(|thread| thread["target"]["id"].as_str().map(str::to_owned));
    let mine = |task: &Value| {
        task.as_str()
            .is_some_and(|id| picked.as_deref() == Some(id) || selected == Some(id))
    };
    let folded: BTreeSet<String> = value["threads"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|thread| {
            thread["done"] == true && thread["target"]["kind"] == "task" && !chosen(&thread["id"])
        })
        .filter_map(|thread| thread["id"].as_str().map(str::to_owned))
        .collect();
    if let Some(comments) = value["comments"].as_array_mut() {
        let mut last = BTreeMap::new();
        let mut said = BTreeMap::new();
        for (index, comment) in comments.iter().enumerate() {
            let thread = comment["thread"].as_str().unwrap_or_default();
            if folded.contains(thread) {
                if comment["actor"] != "controller" {
                    last.insert(thread.to_owned(), index);
                }
                if comment["actor"] == "commander" {
                    said.insert(thread.to_owned(), index);
                }
            }
        }
        let kept: BTreeSet<usize> = last.into_values().chain(said.into_values()).collect();
        let mut index = 0;
        comments.retain(|comment| {
            index += 1;
            !folded.contains(comment["thread"].as_str().unwrap_or_default())
                || kept.contains(&(index - 1))
        });
    }
    let shown: BTreeSet<String> = value["comments"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| row["id"].as_str().map(str::to_owned))
        .collect();
    let cited: BTreeSet<String> = value["delivery"]["prior_main"]
        .as_object()
        .into_iter()
        .flat_map(|prior| prior.values())
        .filter_map(|row| row["attempt"].as_str().map(str::to_owned))
        .collect();
    if let Some(attempts) = value["delivery"]["attempts"].as_array_mut() {
        let mut latest = BTreeMap::new();
        for attempt in attempts.iter() {
            latest.insert(
                (
                    attempt["thread"].to_string(),
                    attempt["session"].to_string(),
                ),
                attempt["id"].to_string(),
            );
        }
        let latest: BTreeSet<String> = latest.into_values().collect();
        attempts.retain(|attempt| {
            chosen(&attempt["thread"])
                || latest.contains(&attempt["id"].to_string())
                || attempt["id"].as_str().is_some_and(|id| cited.contains(id))
                || attempt["messages"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|message| message["id"].as_str().is_some_and(|id| shown.contains(id)))
        });
    }
    let settled = |phase: &Value| matches!(phase.as_str(), Some("accepted" | "cancelled"));
    for goal in value["goals"].as_array_mut().into_iter().flatten() {
        for work in goal["work"].as_array_mut().into_iter().flatten() {
            if !settled(&work["phase"]) || mine(&work["task"]) {
                continue;
            }
            for condition in work["conditions"].as_array_mut().into_iter().flatten() {
                if let Some(text) = condition["text"].as_str()
                    && text.chars().count() > 160
                {
                    let mut short: String = text.chars().take(160).collect();
                    short.push('…');
                    condition["text"] = Value::String(short);
                    condition["text_preview"] = Value::Bool(true);
                }
            }
        }
    }
    for task in value["journal"]["tasks"]
        .as_array_mut()
        .into_iter()
        .flatten()
    {
        if settled(&task["state"]["phase"])
            && !mine(&task["id"])
            && let Some(row) = task.as_object_mut()
        {
            row.remove("assessments");
        }
    }
    for question in value["questions"].as_array_mut().into_iter().flatten() {
        let open = question["state"]
            .as_str()
            .is_some_and(|state| matches!(state, "waiting" | "yours" | "stale"));
        if !open
            && !chosen(&question["thread"])
            && let Some(row) = question.as_object_mut()
        {
            for key in ["basis", "response_basis", "body_html", "grounds_html"] {
                row.remove(key);
            }
        }
    }
    let mut named = BTreeSet::new();
    fn strings<'a>(value: &'a Value, into: &mut BTreeSet<&'a str>) {
        match value {
            Value::String(text) => {
                into.insert(text);
            }
            Value::Array(rows) => rows.iter().for_each(|row| strings(row, into)),
            Value::Object(rows) => rows.values().for_each(|row| strings(row, into)),
            _ => {}
        }
    }
    if let Some(rows) = value.as_object() {
        for (key, row) in rows {
            if key != "sessions" {
                strings(row, &mut named);
            }
        }
    }
    let named: BTreeSet<String> = named.into_iter().map(str::to_owned).collect();
    if let Some(sessions) = value["sessions"].as_array_mut() {
        sessions.retain(|session| session["id"].as_str().is_some_and(|id| named.contains(id)));
    }
}

fn narrow_to_open_work(value: &mut Value, selected: Option<&str>) {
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
    use super::{narrow_to_open_work, scope_value};
    use serde_json::{Value, json};

    /// A board of `threads` task conversations, one open and the rest folded, with
    /// `history` messages and delivery attempts each, beside another board that
    /// grows by `elsewhere` conversations of the same size.
    fn board(threads: usize, history: usize, elsewhere: usize) -> Value {
        let mut rows = vec![];
        let (mut comments, mut attempts, mut proposals, mut tasks, mut work) =
            (vec![], vec![], vec![], vec![], vec![]);
        let mut add = |id: String, mission: &str, done: bool, rows: &mut Vec<Value>| {
            rows.push(json!({"id": id, "done": done, "target": {"kind": "task", "id": id}, "status": {"needs_me": false}}));
            for n in 0..history {
                let actor = if n % 5 == 0 { "commander" } else { "worker" };
                comments.push(json!({"id": format!("{id}-c{n:04}"), "thread": id, "actor": actor, "body": "x".repeat(400)}));
                attempts.push(json!({"id": format!("{id}-a{n:04}"), "thread": id, "session": "worker", "messages": [{"id": format!("{id}-c{n:04}"), "digest": "d"}]}));
                proposals.push(json!({"id": format!("{id}-p{n:04}"), "thread": id}));
            }
            tasks.push(json!({"id": id, "mission": mission, "state": {"phase": if done { "accepted" } else { "running" }}, "assessments": [{"summary": "y".repeat(300)}]}));
            if mission == "m" {
                work.push(json!({"task": id, "phase": if done { "accepted" } else { "running" }, "conditions": [{"square": "met", "text": "z".repeat(600)}]}));
            }
        };
        let mut on_board = vec![];
        for n in 0..threads {
            let id = format!("t{n}");
            on_board.push(json!(id));
            add(id, "m", n > 0, &mut rows);
        }
        let mut other = vec![];
        for n in 0..elsewhere {
            let id = format!("o{n}");
            other.push(json!(id));
            add(id, "n", true, &mut rows);
        }
        json!({
            "boards": {"list": [
                {"key": "mission:m", "threads": on_board, "goals": ["m"]},
                {"key": "mission:n", "threads": other, "goals": ["n"]},
            ]},
            "threads": rows,
            "comments": comments,
            "delivery": {"attempts": attempts, "pending": [], "prior_main": {}},
            "questions": [
                {"id": "q-open", "thread": "o0", "state": "yours", "basis": "b"},
                {"id": "q-done", "thread": "t1", "state": "answered", "basis": "b", "response_basis": "r"},
            ],
            "wiki": {"proposals": proposals, "owed": [], "decisions_made": [], "report_reviews": []},
            "frames": [], "interpretations": [],
            "journal": {"tasks": tasks},
            "goals": [{"mission": "m", "work": work}, {"mission": "n", "work": [{"task": "o0", "phase": "accepted", "conditions": []}]}],
            "sessions": [{"id": "worker", "label": "W"}, {"id": "retired", "label": "R"}],
            "drafts": [{"id": "draft-1", "body": "kept"}],
            "stats": {"tasks": []}, "terminal": {"statements": []}, "grants": [{"session": "worker"}],
        })
    }

    /// The screen's own narrowing of folded work, then the board's scope, as `screen_value` and the server apply them.
    fn scoped(mut value: Value, selected: Option<&str>) -> Value {
        narrow_to_open_work(&mut value, selected);
        scope_value(&mut value, "mission:m", selected);
        value
    }

    fn ids(value: &Value, list: &str) -> Vec<String> {
        value
            .pointer(list)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|row| row["id"].as_str().map(str::to_owned))
            .collect()
    }

    #[test]
    fn a_scoped_screen_holds_its_board_and_keeps_what_a_card_or_a_decision_draws() {
        let value = scoped(board(3, 6, 2), None);
        assert_eq!(value["scope"], "mission:m");
        // The open conversation keeps everything; folded ones keep their last words and the commander's line.
        let shown = ids(&value, "/comments");
        assert_eq!(shown.iter().filter(|id| id.starts_with("t0-")).count(), 6);
        assert_eq!(
            shown
                .iter()
                .filter(|id| id.starts_with("t1-"))
                .collect::<Vec<_>>(),
            ["t1-c0005"]
        );
        assert!(
            shown.iter().all(|id| id.starts_with('t')),
            "another board's messages leaked: {shown:?}"
        );
        // An unanswered decision elsewhere stays, with the row of its conversation.
        assert_eq!(ids(&value, "/questions"), ["q-open", "q-done"]);
        assert!(ids(&value, "/threads").contains(&"o0".to_owned()));
        assert!(value["questions"][1].get("basis").is_none());
        assert_eq!(value["questions"][0]["basis"], "b");
        // Settled work keeps the start of its conditions; open work keeps them whole.
        let work = &value["goals"][0]["work"];
        assert_eq!(
            work[0]["conditions"][0]["text"].as_str().unwrap().len(),
            600
        );
        assert_eq!(work[1]["conditions"][0]["text_preview"], true);
        assert!(value["goals"][1]["work"].as_array().unwrap().is_empty());
        assert!(value["journal"]["tasks"][1].get("assessments").is_none());
        assert!(value["journal"]["tasks"][0].get("assessments").is_some());
        // Drafts stay as the screen carried them; history-wide sections leave.
        assert_eq!(ids(&value, "/drafts"), ["draft-1"]);
        assert!(value.get("stats").is_none() && value.get("terminal").is_none());
        assert_eq!(value["grants"], json!([]));
        assert_eq!(ids(&value, "/sessions"), ["worker"]);
    }

    #[test]
    fn the_selected_conversation_keeps_its_whole_history_inside_a_scope() {
        let value = scoped(board(3, 6, 0), Some("t2"));
        let shown = ids(&value, "/comments");
        assert_eq!(shown.iter().filter(|id| id.starts_with("t2-")).count(), 6);
        let attempts = ids(&value, "/delivery/attempts");
        assert_eq!(
            attempts.iter().filter(|id| id.starts_with("t2-")).count(),
            6
        );
        assert!(value["journal"]["tasks"][2].get("assessments").is_some());
        assert_eq!(
            value["goals"][0]["work"][2]["conditions"][0]["text"]
                .as_str()
                .unwrap()
                .len(),
            600
        );
    }

    #[test]
    fn a_scoped_screen_does_not_grow_with_history_outside_its_board_or_inside_folded_conversations()
    {
        let size = |threads, history, elsewhere| {
            let mut value = scoped(board(threads, history, elsewhere), None);
            value["sessions"] = json!([]);
            serde_json::to_vec(&value).unwrap().len()
        };
        let base = size(4, 10, 3);
        // Twice the conversations on another board: the scoped answer does not change.
        assert_eq!(size(4, 10, 6), base);
        // Twice the history inside every folded conversation: only the open one grows.
        let open_growth = size(1, 20, 3) - size(1, 10, 3);
        assert_eq!(size(4, 20, 3) - base, open_growth);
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
