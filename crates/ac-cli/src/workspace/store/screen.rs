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

const WHOLE_LINKED_REPORTS: usize = 128 * 1024;

pub(super) fn linked_tasks(
    value: &Value,
    selected: Option<&str>,
) -> std::collections::BTreeSet<String> {
    let rows = |key: &str| value[key].as_array().into_iter().flatten();
    let Some(thread) = rows("threads").find(|row| selected.is_some_and(|id| row["id"] == id))
    else {
        return Default::default();
    };
    let target = &thread["target"];
    let mut linked: std::collections::BTreeSet<String> = rows("interpretations")
        .filter(|row| row["thread"] == thread["id"] || row["object"] == target["id"])
        .filter_map(|row| row["object"].as_str().map(str::to_owned))
        .collect();
    linked.extend(
        value["journal"]["tasks"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|task| target["kind"] == "mission" && task["mission"] == target["id"])
            .filter_map(|task| task["id"].as_str().map(str::to_owned)),
    );
    linked
}

fn short(row: &Value, keys: &[&str]) -> Value {
    let mut short: serde_json::Map<String, Value> = keys
        .iter()
        .filter_map(|key| Some(((*key).to_owned(), row.get(*key)?.clone())))
        .collect();
    if let Some(summary) = row["summary"].as_str() {
        let mut text: String = summary.chars().take(200).collect();
        if text.len() < summary.len() {
            text.push('…');
            short.insert("summary_preview".into(), Value::Bool(true));
        }
        short.insert("summary".into(), Value::String(text));
    }
    Value::Object(short)
}

fn trim(value: &mut Value, selected: Option<&str>) {
    let linked = linked_tasks(value, selected);
    let target = value["threads"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|row| selected.is_some_and(|id| row["id"] == id) && row["target"]["kind"] == "task")
        .map(|row| row["target"]["id"].clone());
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
            if let Some(body) = reply["body"].as_str()
                && body.chars().count() > 512
            {
                let mut short: String = body.chars().take(512).collect();
                short.push('…');
                reply["body"] = Value::String(short);
                reply["body_preview"] = Value::Bool(true);
            }
        }
    }
    trim_tasks(value, selected, target.as_ref(), &linked);
    narrow_to_open_work(value, selected);
}

fn trim_tasks(
    value: &mut Value,
    selected: Option<&str>,
    target: Option<&Value>,
    linked: &std::collections::BTreeSet<String>,
) {
    use std::collections::{BTreeMap, BTreeSet};
    let own = |id: &Value| Some(id) == target || id.as_str().is_some_and(|id| selected == Some(id));
    let within = |id: &Value| id.as_str().is_some_and(|id| linked.contains(id));
    let mut newest: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    let mut cards: Vec<(String, String, usize)> = Vec::new();
    for task in value["journal"]["tasks"].as_array().into_iter().flatten() {
        for report in task["reports"].as_array().into_iter().flatten() {
            let (at, id) = (text(&report["recorded_at"]), text(&report["id"]));
            newest
                .entry(text(&task["mission"]))
                .or_default()
                .push((at.clone(), id.clone()));
            if within(&task["id"]) && !own(&task["id"]) {
                cards.push((at, id, report.to_string().len()));
            }
        }
    }
    let recent: BTreeSet<String> = newest
        .into_values()
        .flat_map(|mut rows| {
            rows.sort_by(|a, b| b.cmp(a));
            rows.into_iter().take(5).map(|row| row.1)
        })
        .collect();
    cards.sort_by(|a, b| b.cmp(a));
    let mut left = WHOLE_LINKED_REPORTS;
    let whole: BTreeSet<String> = cards
        .into_iter()
        .map_while(|(_, id, size)| {
            left = left.checked_sub(size)?;
            Some(id)
        })
        .collect();
    for task in value["journal"]["tasks"]
        .as_array_mut()
        .into_iter()
        .flatten()
    {
        if own(&task["id"]) {
            continue;
        }
        let linked = within(&task["id"]);
        let Some(row) = task.as_object_mut() else {
            continue;
        };
        row.remove("reference");
        row.remove("sorties");
        if let Some(revisions) = row.get_mut("revisions").and_then(Value::as_array_mut)
            && let Some(last) = revisions.last()
        {
            *revisions = vec![short(last, &["revision", "mission_revision", "title"])];
        }
        if let Some(reports) = row.get_mut("reports").and_then(Value::as_array_mut) {
            let last = reports.last().map(|report| text(&report["id"]));
            reports.retain_mut(|report| {
                let id = text(&report["id"]);
                if whole.contains(&id) {
                    return true;
                }
                *report = short(report, &["id", "outcome", "actor", "recorded_at", "commit"]);
                report["cut"] = Value::Bool(true);
                linked || recent.contains(&id) || last.as_ref() == Some(&id)
            });
        }
        if let Some(assessments) = row.get_mut("assessments").and_then(Value::as_array_mut)
            && let Some(last) = assessments.last().cloned()
        {
            let keys = ["id", "report", "verdict", "consumer", "recorded_at"];
            *assessments = vec![if linked { last } else { short(&last, &keys) }];
        }
    }
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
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
        let shut = &value["journal"]["tasks"][1]["reports"];
        assert_eq!(shut[1]["cut"], true);
        assert!(shut[1].get("evidence").is_none());
    }

    #[test]
    fn a_goal_conversation_holds_every_report_the_newest_whole_within_a_bound() {
        let report = |id: String, at: usize| json!({"id": id, "recorded_at": format!("{at:04}"), "outcome": "delivered", "summary": "s".repeat(20_000), "evidence": [{"reference": "r", "observation": "o"}]});
        let task = |n: usize, mission: &str| json!({"id": format!("w{n}"), "mission": mission, "reports": [report(format!("w{n}-old"), n), report(format!("w{n}-new"), 100 + n)], "assessments": [{"id": "a", "summary": "z".repeat(800), "evidence": []}]});
        let tasks: Vec<_> = (0..12)
            .map(|n| task(n, if n < 8 { "goal" } else { "rest" }))
            .collect();
        let read = |selected| {
            let mut value = json!({
                "threads": [{"id": "goal-thread", "target": {"kind": "mission", "id": "goal"}}],
                "journal": {"tasks": tasks},
            });
            trim(&mut value, selected);
            value["journal"]["tasks"].clone()
        };
        let rows = |tasks: &serde_json::Value, goal: bool| -> Vec<(String, bool)> {
            tasks.as_array().unwrap()[if goal { 0..8 } else { 8..12 }]
                .iter()
                .flat_map(|task| task["reports"].as_array().unwrap().clone())
                .map(|row| (row["id"].as_str().unwrap().to_owned(), row["cut"] == true))
                .collect()
        };
        let open = read(Some("goal-thread"));
        let held = rows(&open, true);
        assert_eq!(held.len(), 16);
        let whole: Vec<_> = held.iter().filter(|row| !row.1).map(|row| &row.0).collect();
        assert_eq!(
            whole,
            ["w2-new", "w3-new", "w4-new", "w5-new", "w6-new", "w7-new"]
        );
        assert_eq!(
            open[0]["assessments"][0]["summary"].as_str().unwrap().len(),
            800
        );
        assert!(open.to_string().len() < 200_000);
        let shut = read(None);
        assert!(rows(&shut, true).iter().all(|row| row.1));
        assert_eq!(rows(&shut, true).len(), 8);
        assert_eq!(rows(&shut, false).len(), 5);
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
