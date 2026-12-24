use crate::{
    journal::types::Journal,
    workspace::types::{Target, Thread},
};
use serde_json::Value;
use std::collections::HashSet;

const WHOLE_LINKED_REPORTS: usize = 64 * 1024;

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

pub(super) fn cards<'a>(
    open: Option<&'a Thread>,
    interpretations: &'a [Value],
    journal: &'a Journal,
) -> HashSet<&'a str> {
    let Some(open) = open else {
        return HashSet::new();
    };
    let named = interpretations
        .iter()
        .filter(|row| row["thread"] == open.id);
    let mut cards: HashSet<_> = named.filter_map(|row| row["object"].as_str()).collect();
    match &open.target {
        Target::Task { id } => cards.extend([id.as_str()]),
        Target::Mission { id } => {
            let tasks = journal.tasks.iter().filter(|t| t.mission == *id);
            cards.extend(tasks.map(|t| t.id.as_str()));
        }
        _ => {}
    }
    cards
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

pub(super) fn recent_reports(journal: &Journal) -> std::collections::BTreeSet<String> {
    let mut newest = std::collections::BTreeMap::<&str, Vec<(&str, &str)>>::new();
    for task in &journal.tasks {
        let rows = newest.entry(&task.mission).or_default();
        rows.extend(task.reports.iter().map(|r| (&*r.recorded_at, &*r.id)));
    }
    newest
        .into_values()
        .flat_map(|mut rows| {
            rows.sort_by(|a, b| b.cmp(a));
            rows.into_iter().take(5).map(|row| row.1.to_owned())
        })
        .collect()
}

pub(super) fn trim_tasks(
    value: &mut Value,
    selected: Option<&str>,
    target: Option<&Value>,
    linked: &std::collections::BTreeSet<String>,
    recent: &std::collections::BTreeSet<String>,
) {
    use std::collections::BTreeSet;
    let own = |id: &Value| Some(id) == target || id.as_str().is_some_and(|id| selected == Some(id));
    let within = |id: &Value| id.as_str().is_some_and(|id| linked.contains(id));
    let mut cards: Vec<(String, String, usize)> = Vec::new();
    for task in value["journal"]["tasks"].as_array().into_iter().flatten() {
        for report in task["reports"].as_array().into_iter().flatten() {
            let (at, id) = (text(&report["recorded_at"]), text(&report["id"]));
            if within(&task["id"]) && !own(&task["id"]) {
                cards.push((at, id, report.to_string().len()));
            }
        }
    }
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
            let mut kept = last;
            if !whole.contains(&text(&kept["report"])) {
                kept = short(&kept, &keys);
                kept["cut"] = Value::Bool(true);
            }
            *assessments = vec![kept];
        }
    }
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

#[cfg(test)]
mod tests {
    use super::super::screen::trim;
    use serde_json::json;

    #[test]
    fn an_open_conversation_keeps_its_decisions_grounds_and_its_task_whole() {
        let long = "g".repeat(800);
        let question = |id: &str, thread: &str| json!({"id": id, "thread": thread, "state": "answered", "body": long, "grounds": long, "grounds_html": format!("<p>{long}</p>")});
        let page = |thread: &str| json!({"thread": thread, "decisions": [{"question_body": long, "answer_body": long}]});
        let task = |id: &str| json!({"id": id, "mission": "m", "sorties": [], "reports": [{"id": "r1", "summary": long, "evidence": []}, {"id": "r2", "summary": long, "evidence": []}]});
        let mut value = json!({
            "threads": [{"id": "open", "target": {"kind": "task", "id": "work"}}, {"id": "shut", "target": {"kind": "task", "id": "rest"}}],
            "questions": [question("q1", "open"), question("q2", "shut")],
            "wiki": {"publications": [page("open"), {"thread": "shut", "html": null, "decisions": []}]},
            "journal": {"tasks": [task("work"), task("rest")]},
            "owed_replies": [{"body": long}],
        });
        let whole = value.clone();
        let recent = ["r1".to_owned(), "r2".to_owned()].into();
        trim(&mut value, Some("open"), &recent);
        for part in [
            "/questions/0",
            "/owed_replies",
            "/wiki/publications/0/decisions",
            "/journal/tasks/0",
        ] {
            assert_eq!(value.pointer(part), whole.pointer(part), "{part}");
        }
        assert_eq!(value["questions"][1]["grounds_preview"], true);
        assert!(value["questions"][1].get("grounds_html").is_none());
        assert_eq!(value["wiki"]["publications"][1], json!({"thread": "shut"}));
        let shut = &value["journal"]["tasks"][1]["reports"];
        assert_eq!(shut[1]["cut"], true);
        assert!(shut[1].get("evidence").is_none());
    }

    #[test]
    fn a_goal_conversation_holds_every_report_the_newest_whole_within_a_bound() {
        let report = |id: String, at: usize| json!({"id": id, "recorded_at": format!("{at:04}"), "outcome": "delivered", "summary": "s".repeat(20_000), "evidence": [{"reference": "r", "observation": "o"}]});
        let task = |n: usize, mission: &str| json!({"id": format!("w{n}"), "mission": mission, "reports": [report(format!("w{n}-old"), n), report(format!("w{n}-new"), 100 + n)], "assessments": [{"id": "a", "report": format!("w{n}-new"), "summary": "z".repeat(800), "evidence": []}]});
        let tasks: Vec<_> = (0..12)
            .map(|n| task(n, if n < 8 { "goal" } else { "rest" }))
            .collect();
        let mut recent: std::collections::BTreeSet<_> =
            (3..12).map(|n| format!("w{n}-new")).collect();
        recent.insert("w11-old".to_owned());
        let read = |selected| {
            let mut value = json!({
                "threads": [{"id": "goal-thread", "target": {"kind": "mission", "id": "goal"}}],
                "journal": {"tasks": tasks},
            });
            trim(&mut value, selected, &recent);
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
        assert_eq!(whole, ["w5-new", "w6-new", "w7-new"]);
        assert_eq!(
            open[7]["assessments"][0]["summary"].as_str().unwrap().len(),
            800
        );
        assert_eq!(open[0]["assessments"][0]["summary_preview"], true);
        assert_eq!(open[0]["assessments"][0]["cut"], true);
        assert!(open.to_string().len() < 100_000);
        let shut = read(None);
        assert!(rows(&shut, true).iter().all(|row| row.1));
        assert_eq!(rows(&shut, true).len(), 8);
        assert_eq!(rows(&shut, false).len(), 5);
    }
}
