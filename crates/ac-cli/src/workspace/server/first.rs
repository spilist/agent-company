// The first read of a phone: the decisions waiting for the viewer and the boards of the menu,
// with only the rows they refer to. Every row is cut from the board view, so nothing is decided
// again here; a row the screen draws is the same row the full board carries.
use super::{Value, json};
use crate::workspace::board::generated::settled;
use crate::{
    journal::types::Task,
    workspace::{Result, types::Comment},
};
use std::collections::BTreeSet;

fn ids<'a>(rows: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> + 'a {
    let key = key.to_owned();
    rows.as_array()
        .into_iter()
        .flatten()
        .filter_map(move |row| row.get(&key))
}

fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

fn kept(rows: &Value, key: &str, wanted: &BTreeSet<String>) -> Vec<Value> {
    rows.as_array()
        .into_iter()
        .flatten()
        .filter(|row| row[key].as_str().is_some_and(|id| wanted.contains(id)))
        .cloned()
        .collect()
}

fn only(row: &Value, fields: &[&str]) -> Value {
    Value::Object(
        fields
            .iter()
            .filter_map(|field| row.get(*field).map(|v| ((*field).to_owned(), v.clone())))
            .collect(),
    )
}

pub(super) fn project(view: &Value, work: &[Task], messages: &[Comment]) -> Result<Value> {
    let decisions = view["decisions"].clone();
    let by_id = |id: &str| {
        view["questions"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|q| q["id"] == id)
    };
    // The decision's own question, the questions it replaced (as far back as the card counts the
    // wait, 64) and the one that replaced it.
    let mut questions = BTreeSet::new();
    for id in ids(&decisions, "question").filter_map(text) {
        let mut current = by_id(&id);
        if let Some(q) = current
            && let Some(next) = text(&q["superseded_by"])
        {
            questions.insert(next);
        }
        for _ in 0..=64 {
            let Some(q) = current else { break };
            questions.extend(text(&q["id"]));
            current = q["supersedes"].as_str().and_then(by_id);
        }
    }
    let questions = kept(&view["questions"], "id", &questions);

    let mut threads: BTreeSet<String> = ids(&decisions, "thread").filter_map(text).collect();
    let proposals: Vec<_> = view["owed_replies"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|reply| {
            threads.extend(text(&reply["thread"]));
            only(reply, &["thread", "comment", "session", "goal_proposal"])
        })
        .collect();
    for thread in view["threads"].as_array().into_iter().flatten() {
        let status = &thread["status"];
        if status["needs_me"] == true || status["also_needs_me"] == true {
            threads.extend(text(&thread["id"]));
        }
    }
    let mut targets: Vec<Value> = Vec::new();
    for q in &questions {
        if q["about"]["kind"] == "thread" {
            threads.extend(text(&q["about"]["id"]));
        }
        targets.extend(q["affects"].as_array().into_iter().flatten().cloned());
    }
    // Home rows (promises, blocked/waiting work, recent change and each goal's last accepted
    // result) link to their own conversations, so those rows must survive the first read even when
    // the conversation does not otherwise need the viewer or carry a decision.
    let home = &view["home"];
    let requests: BTreeSet<_> = home["requests"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(text)
        .collect();
    threads.extend(requests.iter().cloned());
    for key in ["promises", "blocked"] {
        for row in home[key].as_array().into_iter().flatten() {
            threads.extend(text(&row["thread"]));
        }
    }
    if let Some(recent) = home["recent"].as_object() {
        threads.extend(text(&recent["thread"]));
    }
    for goal in home["goals"].as_array().into_iter().flatten() {
        if let Some(last) = goal["last"].as_object() {
            threads.extend(text(&last["thread"]));
        }
        if let Some(check) = goal["check"].as_object() {
            if let Some(moved) = check["moved"].as_object() {
                threads.extend(moved.get("thread").and_then(text));
            }
            for item in check["items"].as_array().into_iter().flatten() {
                threads.extend(text(&item["task"]));
                if let Some(comment) = item["comment"].as_object() {
                    threads.extend(comment.get("thread").and_then(text));
                }
                if let Some(hold) = item["hold"].as_object() {
                    threads.extend(hold.get("thread").and_then(text));
                }
            }
        }
    }
    // A machine's last work opens its conversation.
    let worked: BTreeSet<String> = view["seat"]["machines"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|m| m["agents"].as_array().into_iter().flatten())
        .flat_map(|a| [&a["last"]["task"], &a["test"]["task"]])
        .filter_map(text)
        .collect();
    for thread in view["threads"].as_array().into_iter().flatten() {
        if thread["target"]["kind"] == "task"
            && thread["target"]["id"]
                .as_str()
                .is_some_and(|t| worked.contains(t))
        {
            threads.extend(text(&thread["id"]));
        }
    }
    let mut threads = kept(&view["threads"], "id", &threads);
    // The phone's first screen draws no conversation's derived work; the board read carries it.
    for thread in &mut threads {
        thread.as_object_mut().map(|row| row.remove("derived"));
    }
    targets.extend(threads.iter().map(|t| t["target"].clone()));

    let mut tasks: BTreeSet<String> = worked;
    let mut missions: BTreeSet<String> = ids(&decisions, "goal").filter_map(text).collect();
    let mut sessions: BTreeSet<String> = proposals
        .iter()
        .filter_map(|row| text(&row["session"]))
        .collect();
    for row in home["promises"].as_array().into_iter().flatten() {
        sessions.extend(text(&row["actor"]));
    }
    if let Some(recent) = home["recent"].as_object() {
        sessions.extend(text(&recent["by"]));
    }
    for row in home["blocked"].as_array().into_iter().flatten() {
        sessions.extend(text(&row["who"]));
    }
    for goal in home["goals"].as_array().into_iter().flatten() {
        if let Some(check) = goal["check"].as_object() {
            if let Some(moved) = check["moved"].as_object() {
                sessions.extend(moved.get("by").and_then(text));
            }
            for item in check["items"].as_array().into_iter().flatten() {
                if let Some(comment) = item["comment"].as_object() {
                    sessions.extend(comment.get("by").and_then(text));
                }
                if let Some(hold) = item["hold"].as_object() {
                    sessions.extend(hold.get("by").and_then(text));
                    sessions.extend(hold.get("respondent").and_then(text));
                }
            }
        }
    }
    for target in &targets {
        let id = text(&target["id"]).unwrap_or_default();
        let _ = match target["kind"].as_str() {
            Some("task") => tasks.insert(id),
            Some("mission") => missions.insert(id),
            Some("session") => sessions.insert(id),
            _ => false,
        };
    }
    let tasks: Vec<Value> = work
        .iter()
        .filter(|task| tasks.contains(&task.id))
        .map(|task| {
            missions.insert(task.mission.clone());
            let titles: Vec<Value> = task
                .revisions
                .iter()
                .map(|r| json!({"title": r.title}))
                .collect();
            json!({"id": task.id, "mission": task.mission, "revisions": titles})
        })
        .collect();
    let missions = kept(&view["journal"]["missions"], "id", &missions);

    for q in &questions {
        for field in [
            &q["actor"],
            &q["respondent"],
            &q["recognition"]["actor"],
            &q["withdrawal"]["actor"],
        ] {
            sessions.extend(text(field));
        }
    }

    let framed: BTreeSet<String> = threads
        .iter()
        .filter_map(|t| text(&t["interpretation"]["frame"]))
        .collect();
    let frames: Vec<Value> = kept(&view["frames"], "id", &framed)
        .iter()
        .map(|f| only(f, &["id", "title"]))
        .collect();
    // A conversation drawn by its title (another one needing the viewer, or a decision's subject)
    // needs the first ordinary message only when neither a frame nor the task supplies its title.
    let subjects: BTreeSet<String> = questions
        .iter()
        .filter(|q| q["about"]["kind"] == "thread")
        .filter_map(|q| text(&q["about"]["id"]))
        .collect();
    let mut unnamed: BTreeSet<String> = threads
        .iter()
        .filter(|t| t["interpretation"]["frame"].is_null())
        .filter(|t| t["target"]["kind"] != "task" || t["target"]["id"] != t["id"])
        .filter(|t| {
            t["status"]["also_needs_me"] == true
                || t["id"]
                    .as_str()
                    .is_some_and(|id| subjects.contains(id) || requests.contains(id))
        })
        .filter_map(|t| text(&t["id"]))
        .collect();
    let mut comments = Vec::new();
    for comment in messages {
        if !comment.landing_review && unnamed.remove(&comment.thread) {
            comments.push(json!({"thread": comment.thread, "body": comment.body}));
        }
    }
    // Pages whose title the decisions' words may name; the client keeps its own matching.
    let words: Vec<String> = questions
        .iter()
        .map(|q| {
            format!(
                "{}\n{}",
                q["body"].as_str().unwrap_or_default(),
                q["grounds"].as_str().unwrap_or_default()
            )
        })
        .collect();
    let pages: BTreeSet<String> = questions
        .iter()
        .filter(|q| q["about"]["kind"] == "wiki")
        .filter_map(|q| text(&q["about"]["id"]))
        .collect();
    let publications: Vec<Value> = view["wiki"]["publications"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| {
            p["state"] == "published"
                && (p["id"].as_str().is_some_and(|id| pages.contains(id))
                    || p["title"]
                        .as_str()
                        .is_some_and(|t| !t.is_empty() && words.iter().any(|w| w.contains(t))))
        })
        .map(|p| only(p, &["id", "title", "state"]))
        .collect();
    // Every goal names itself for the menu; a goal still on the goal overview (Lean `settled`) also
    // carries its pulse, which names only its own rows, so no report body, conversation or history.
    let goals: Vec<Value> = view["goals"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|g| {
            let mut row = only(
                g,
                &[
                    "mission",
                    "repository",
                    "title",
                    "closed",
                    "outcome",
                    "awaiting_outcome",
                    "work_key",
                ],
            );
            let asked = g["work"]
                .as_array()
                .is_some_and(|w| w.iter().any(|w| w["undecided"] == true));
            if !settled(g["closed"] == true, asked) {
                row["pulse"] = g["pulse"].clone();
                for turn in g["pulse"]["turns"].as_array().into_iter().flatten() {
                    sessions.extend(text(&turn["who"]));
                }
                for answer in g["pulse"]["pending_answers"]
                    .as_array()
                    .into_iter()
                    .flatten()
                {
                    sessions.extend(text(&answer["who"]));
                }
                sessions.extend(text(&g["pulse"]["last"]["by"]));
            }
            row
        })
        .collect();
    let sessions = kept(&view["sessions"], "id", &sessions);

    let mut first = json!({
        "view": "first",
        "actor": view["actor"],
        "decisions": decisions,
        "goal_proposals": proposals,
        "questions": questions,
        "threads": threads,
        "goals": goals,
        "boards": view["boards"],
        "repositories": view["repositories"],
        "home": view["home"],
        "sessions": sessions,
        "frames": frames,
        "comments": comments,
        "journal": {"tasks": tasks, "missions": missions},
        "wiki": {"publications": publications},
        "written": view["drafts"].as_array().map_or(0, Vec::len),
    });
    for field in [
        "overlord",
        "seat",
        "push_decisions",
        "push_delivery",
        "installed",
    ] {
        if let Some(value) = view.get(field) {
            first[field] = value.clone();
        }
    }
    Ok(first)
}
