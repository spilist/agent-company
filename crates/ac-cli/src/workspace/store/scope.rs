use serde_json::Value;

pub(in crate::workspace) fn scope_value(value: &mut Value, scope: &str, selected: Option<&str>) {
    use std::collections::BTreeSet;
    let linked = super::linked::linked_tasks(value, selected);
    let named = labels(value);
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
    let unanswered = |row: &Value| {
        row["state"]
            .as_str()
            .is_some_and(|state| matches!(state, "waiting" | "yours" | "stale"))
    };
    let owed = value["owed_replies"].as_array().into_iter().flatten();
    let proposed = owed.filter(|row| !row["goal_proposal"].is_null());
    let asked: BTreeSet<String> = value["questions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| unanswered(row))
        .chain(proposed)
        .filter_map(|row| row["thread"].as_str().map(str::to_owned))
        .collect();
    let mut replaced = BTreeSet::new();
    for row in value["questions"].as_array().into_iter().flatten().rev() {
        if (unanswered(row) || row["id"].as_str().is_some_and(|id| replaced.contains(id)))
            && let Some(id) = row["supersedes"].as_str()
        {
            replaced.insert(id.to_owned());
        }
    }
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
    let mut tasks: BTreeSet<String> = value["threads"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|thread| within(thread, "id") && thread["target"]["kind"] == "task")
        .filter_map(|thread| thread["target"]["id"].as_str().map(str::to_owned))
        .collect();
    tasks.extend(linked.iter().cloned());
    keep(&mut value["threads"], &|row| {
        within(row, "id") || attention(row)
    });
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
    let held = |row: &Value| row["thread"].as_str().is_some_and(|id| rows.contains(id));
    keep(&mut value["comments"], &held);
    let owed = value["owed_replies"].as_array().map_or(0, Vec::len);
    keep(&mut value["owed_replies"], &|row| {
        within(row, "thread") || !row["goal_proposal"].is_null()
    });
    let kept = value["owed_replies"].as_array().map_or(0, Vec::len);
    value["owed_replies_elsewhere"] = (owed - kept).into();
    keep(&mut value["frames"], &held);
    keep(&mut value["delivery"]["attempts"], &|row| {
        within(row, "thread")
    });
    keep(&mut value["delivery"]["pending"], &|row| {
        within(row, "thread")
    });
    keep(&mut value["questions"], &|row| {
        within(row, "thread")
            || unanswered(row)
            || row["id"].as_str().is_some_and(|id| replaced.contains(id))
    });
    for section in ["proposals", "owed", "decisions_made"] {
        keep(&mut value["wiki"][section], &|row| within(row, "thread"));
    }
    keep(&mut value["wiki"]["report_reviews"], &|row| {
        row["task"]
            .as_str()
            .is_some_and(|task| tasks.contains(task))
    });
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
                work.retain(|row| row["task"].as_str().is_some_and(|id| linked.contains(id)));
            }
        }
    }
    if let Some(row) = value.as_object_mut() {
        row.remove("stats");
        row.remove("terminal");
        row.insert("grants".into(), Value::Array(vec![]));
        row.insert("scope".into(), Value::String(scope.to_owned()));
    }
    value["labels"] = elsewhere(named, value);
    finished_detail(value, selected);
}

fn labels(value: &Value) -> Value {
    use std::collections::{BTreeMap, BTreeSet};
    let rows = |rows: &'_ Value| rows.as_array().cloned().unwrap_or_default();
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let mut boards = BTreeMap::new();
    for board in rows(&value["boards"]["list"]) {
        for id in rows(&board["threads"]) {
            boards
                .entry(text(&id))
                .or_insert_with(|| board["key"].clone());
        }
    }
    let frames: BTreeMap<String, Value> = rows(&value["frames"])
        .iter()
        .map(|frame| (text(&frame["id"]), frame["title"].clone()))
        .collect();
    let mut opening: BTreeMap<String, String> = BTreeMap::new();
    for comment in value["comments"].as_array().into_iter().flatten() {
        if comment["landing_review"].as_bool() != Some(true) {
            opening.entry(text(&comment["thread"])).or_insert_with(|| {
                let words: Vec<&str> = comment["body"]
                    .as_str()
                    .unwrap_or_default()
                    .split_whitespace()
                    .collect();
                words.join(" ").chars().take(95).collect()
            });
        }
    }
    let mut open = BTreeSet::new();
    let mut threads = Vec::new();
    for thread in value["threads"].as_array().into_iter().flatten() {
        let id = text(&thread["id"]);
        let frame = frames.get(&text(&thread["interpretation"]["frame"]));
        let task = &thread["target"]["id"];
        if frame.is_none() && thread["target"]["kind"] == "task" && *task == thread["id"] {
            open.insert(id);
            continue;
        }
        let title = frame
            .cloned()
            .unwrap_or_else(|| Value::String(opening.get(&id).cloned().unwrap_or_default()));
        let mut row = serde_json::json!({"id": id, "title": title});
        if let Some(board) = boards.get(&id) {
            row["board"] = board.clone();
        }
        if thread["target"]["kind"] == "task" {
            row["task"] = task.clone();
        }
        threads.push(row);
    }
    let tasks: Vec<Value> = value["journal"]["tasks"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|task| {
            let id = text(&task["id"]);
            let title = task["revisions"].as_array().and_then(|rows| rows.last());
            let mut row = serde_json::json!({"id": id, "mission": task["mission"], "title": title.map(|last| last["title"].clone())});
            if open.contains(&id) {
                row["open"] = Value::Bool(true);
            }
            row
        })
        .collect();
    serde_json::json!({"threads": threads, "tasks": tasks})
}

fn elsewhere(mut labels: Value, value: &Value) -> Value {
    let held = |rows: &Value| -> std::collections::BTreeSet<String> {
        rows.as_array()
            .into_iter()
            .flatten()
            .filter_map(|row| row["id"].as_str().map(str::to_owned))
            .collect()
    };
    let (threads, tasks) = (held(&value["threads"]), held(&value["journal"]["tasks"]));
    for list in ["threads", "tasks"] {
        if let Some(rows) = labels[list].as_array_mut() {
            rows.retain(|row| {
                let id = row["id"].as_str().unwrap_or_default();
                match list {
                    "threads" => !threads.contains(id),
                    _ => !tasks.contains(id) || (row["open"] == true && !threads.contains(id)),
                }
            });
        }
    }
    labels
}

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
    for question in value["questions"].as_array_mut().into_iter().flatten() {
        let open = question["state"]
            .as_str()
            .is_some_and(|state| matches!(state, "waiting" | "yours" | "stale"));
        if !open
            && !chosen(&question["thread"])
            && let Some(row) = question.as_object_mut()
        {
            for key in [
                "basis",
                "response_basis",
                "body_html",
                "grounds_html",
                "rule_changes",
                "rule_changes_html",
            ] {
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
            if key == "delivery" {
                for (part, rows) in row.as_object().into_iter().flatten() {
                    if part != "receivers" {
                        strings(rows, &mut named);
                    }
                }
            } else if key != "sessions" {
                strings(row, &mut named);
            }
        }
    }
    let named: BTreeSet<String> = named.into_iter().map(str::to_owned).collect();
    if let Some(sessions) = value["sessions"].as_array_mut() {
        sessions.retain(|session| session["id"].as_str().is_some_and(|id| named.contains(id)));
    }
    if let Some(receivers) = value["delivery"]["receivers"].as_array_mut() {
        receivers.retain(|row| row["session"].as_str().is_some_and(|id| named.contains(id)));
    }
}

#[cfg(test)]
#[path = "scope_tests.rs"]
mod tests;
