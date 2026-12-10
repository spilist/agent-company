use super::{Result, client, slots};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn readings(
    view: &Value,
    acting: Option<&str>,
    subject: &str,
    keep: bool,
    extra: Option<Value>,
) -> Vec<Value> {
    let mut out: Vec<Value> = view["conditions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|condition| condition["session"] == json!(acting))
        .filter(|condition| condition["subject"].as_str() != Some(subject))
        .map(|condition| {
            let level = condition
                .get("reported")
                .unwrap_or(&condition["level"]);
            json!({"subject": condition["subject"], "level": level, "summary": condition["summary"]})
        })
        .collect();
    if keep && let Some(extra) = extra {
        out.push(extra);
    }
    out
}

fn submit(endpoint: &str, starter: &Path, name: &str, tag: &str, command: Value) -> Result<()> {
    let request = json!({"key": format!("{name}-{tag}"), "command": command});
    client::json_call(endpoint, starter, "commands", Some(&request))?;
    Ok(())
}

fn publish(
    endpoint: &str,
    starter: &Path,
    name: &str,
    prefix: &str,
    list: Vec<Value>,
) -> Result<()> {
    let command = json!({"operation":"observe","valid_seconds":600,"readings":list});
    let digest = crate::storage::digest(serde_json::to_string(&command)?.as_bytes());
    let tag = format!("{prefix}-{}", &digest[..16]);
    let _ = submit(endpoint, starter, name, &tag, command);
    Ok(())
}

pub fn subject(name: &str) -> String {
    format!("Worker {name} ownerless change")
}

pub fn show_ownerless(
    endpoint: &str,
    starter: &Path,
    name: &str,
    acting: Option<&str>,
    view: &Value,
    tree: &Path,
) -> Result<()> {
    let changes = slots::uncommitted(tree)?;
    let first = changes.lines().next().unwrap_or("").trim();
    let summary = format!("Worker {name} ended with uncommitted changes in {first}");
    let extra = json!({"subject": subject(name), "level": "attention", "summary": summary});
    let list = readings(view, acting, &subject(name), true, Some(extra));
    publish(endpoint, starter, name, "ownerless", list)
}

pub fn clear_ownerless(
    endpoint: &str,
    starter: &Path,
    name: &str,
    acting: Option<&str>,
    view: &Value,
) -> Result<()> {
    let has_row = view["conditions"].as_array().is_some_and(|conditions| {
        conditions.iter().any(|condition| {
            condition["session"] == json!(acting)
                && condition["subject"].as_str() == Some(subject(name).as_str())
        })
    });
    if !has_row {
        return Ok(());
    }
    let list = readings(view, acting, &subject(name), false, None);
    publish(endpoint, starter, name, "ownerless-clear", list)
}

pub fn return_to_ready(
    endpoint: &str,
    starter: &Path,
    name: &str,
    task: &Value,
    thread: &Value,
    revision: &Value,
) -> Result<()> {
    let command = json!({"operation":"revise","task":task["id"],"expected":thread["basis"]["task"]["expected"],"title":revision["title"],"requirements":revision["requirements"],"consumer":revision["consumer"],"reason":"The worker session ended; returning the task to ready"});
    let _ = name;
    client::json_call(
        endpoint,
        starter,
        "commands",
        Some(&json!({"key": format!("{name}-revise-to-ready"), "command": command})),
    )?;
    Ok(())
}

pub(super) fn held(name: &str) -> Result<(String, PathBuf, PathBuf, Value)> {
    let slots = slots::list()?;
    let mut all = slots["slots"].as_array().into_iter().flatten();
    let slot = all.find(|slot| slot["owner"] == name);
    let slot = slot.ok_or_else(|| format!("No work slot is held for worker {name}"))?;
    let tree = PathBuf::from(slot["tree"].as_str().unwrap_or_default());
    let files = tree.join(".worker");
    let record = serde_json::from_slice(&fs::read(files.join("worker.json"))?)?;
    let token = slot["token"].as_str().unwrap_or_default();
    Ok((token.into(), tree, files, record))
}

pub(super) fn base() -> Result<String> {
    Ok(std::env::var("AC_OVERLORD")
        .map_err(|_| "Set AC_OVERLORD to the overlord daemon's address")?)
}

pub(super) fn named<'a>(list: &'a Value, key: &str, id: &Value) -> Option<&'a Value> {
    list.as_array()?.iter().find(|item| item[key] == *id)
}

pub(super) fn source(view: &Value, task: &Value) -> Result<Value> {
    let tasks = &view["journal"]["tasks"];
    let task = named(tasks, "id", task).ok_or("The workspace has no such task")?;
    let mission = named(&view["journal"]["missions"], "id", &task["mission"]);
    let revisions = mission.ok_or("The task has no mission")?["revisions"].as_array();
    let last = revisions.and_then(|revisions| revisions.last());
    Ok(last.ok_or("The mission has no revision")?["source"].clone())
}

/// The repository a task's worker starts in: the task's own, else its goal's, else the home one.
pub(super) fn repository(view: &Value, task: &Value) -> Result<String> {
    let task =
        named(&view["journal"]["tasks"], "id", task).ok_or("The workspace has no such task")?;
    let mission = named(&view["journal"]["missions"], "id", &task["mission"]);
    let slug = |value: Option<&Value>| value.and_then(|v| v.as_str()).map(str::to_owned);
    Ok(super::super::repositories::generated::repository_of(
        &slug(task.get("repository")),
        &slug(mission.and_then(|m| m.get("repository"))),
    ))
}

/// The task's own conversation, refused while another session is working the task.
pub(super) fn conversation<'a>(view: &'a Value, task: &Value, name: &str) -> Result<&'a Value> {
    let thread = named(&view["threads"], "id", task).ok_or("The task has no conversation")?;
    let phase = named(&view["journal"]["tasks"], "id", task).map(|task| &task["state"]["phase"]);
    let holder = &thread["session"];
    if phase == Some(&json!("running")) && *holder != json!(name) {
        return Err(format!(
            "Refused: session {holder} is working task {task}; nothing was taken from it"
        )
        .into());
    }
    Ok(thread)
}
