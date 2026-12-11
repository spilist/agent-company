use super::{Result, client, fresh, slots};
use serde_json::{Value, json};
use std::path::Path as StdPath;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

static SEQ: AtomicU64 = AtomicU64::new(0);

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
    let command = json!({"operation":"observe","valid_seconds":3600,"readings":list});
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tag = format!("{}-{}-{}-{}", prefix, std::process::id(), nanos, seq);
    let _ = submit(endpoint, starter, name, &tag, command);
    Ok(())
}

fn fresh(endpoint: &str, starter: &Path) -> Result<Value> {
    client::json_call(endpoint, starter, "state", None)
}

/// The three board subjects that name one worker, by suffix; builders and the sweep share them.
pub const SUFFIXES: [&str; 3] = [" ownerless change", " exit blocked", " live agent in slot"];

pub fn subject(name: &str) -> String {
    format!("Worker {name}{}", SUFFIXES[0])
}

pub fn exit_subject(name: &str) -> String {
    format!("Worker {name}{}", SUFFIXES[1])
}

pub fn live_subject(name: &str) -> String {
    format!("Worker {name}{}", SUFFIXES[2])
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
    show(
        endpoint,
        starter,
        name,
        acting,
        view,
        subject(name),
        "ownerless",
        summary,
    )
}

pub fn clear_ownerless(
    endpoint: &str,
    starter: &Path,
    name: &str,
    acting: Option<&str>,
    view: &Value,
) -> Result<()> {
    clear(
        endpoint,
        starter,
        name,
        acting,
        view,
        subject(name),
        "ownerless-clear",
    )
}

#[allow(clippy::too_many_arguments)]
fn show(
    endpoint: &str,
    starter: &Path,
    name: &str,
    acting: Option<&str>,
    view: &Value,
    subject: String,
    prefix: &str,
    summary: String,
) -> Result<()> {
    if fresh::fresh_row(view, acting, &subject, &summary) {
        return Ok(());
    }
    let extra = json!({"subject": subject.clone(), "level": "attention", "summary": summary});
    let latest = fresh(endpoint, starter)?;
    let list = readings(&latest, acting, &subject, true, Some(extra));
    publish(endpoint, starter, name, prefix, list)
}

#[allow(clippy::too_many_arguments)]
fn clear(
    endpoint: &str,
    starter: &Path,
    name: &str,
    acting: Option<&str>,
    view: &Value,
    subject: String,
    prefix: &str,
) -> Result<()> {
    if !fresh::has_row(view, acting, &subject) {
        return Ok(());
    }
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tag = format!("{}-{}-{}-{}", prefix, std::process::id(), nanos, seq);
    let request = json!({"key": format!("{name}-{tag}"), "command": {"operation": "retract", "subjects": [subject]}});
    client::json_call_timed(endpoint, starter, "commands", Some(&request), 8)?;
    Ok(())
}
pub fn exit_summary(name: &str, pane: &str, reason: &str) -> String {
    let mut bare = reason;
    while let Some(rest) = bare.strip_prefix("overlord: ") {
        bare = rest;
    }
    let shown: String = reason.chars().take(60).collect();
    let action = match bare {
        "pane does not run an agent" => {
            "Ask the pane owner to close the pane or confirm session registration.".to_owned()
        }
        "agent state is unknown" => format!(
            "Wait for overlord to report the state of pane {pane}, then run ac worker pass."
        ),
        "agent state is a guess" => format!(
            "Wait for overlord to report the exact state of pane {pane}, then run ac worker pass."
        ),
        "agent is not idle" => {
            format!("Wait for the agent in pane {pane} to be idle, then run ac worker pass.")
        }
        "agent waits for an answer" => {
            format!("Answer the question in pane {pane}, then run ac worker pass.")
        }
        "agent input is not clear" => format!(
            "Input in pane {pane} is not confirmed empty. Ask the pane owner to check, then run ac worker pass."
        ),
        "agent does not report whether its input is clear" => format!(
            "Check the input in pane {pane} and ask the pane owner whether it holds a draft, then run ac worker pass."
        ),
        "pane is in a tmux mode" => {
            format!("Exit tmux mode in pane {pane}, then run ac worker pass.")
        }
        "pane does not run the expected session" => format!(
            "Ask the pane owner to check that pane {pane} runs this session, then run ac worker pass."
        ),
        "exit not typed" => {
            format!("Ask the pane owner to close pane {pane} or confirm session registration.")
        }
        _ => format!(
            "Ask the pane owner to check pane {pane} ({shown}), then run ac worker pass. Do not type into the pane."
        ),
    };
    let summary = format!("Worker {name} exit blocked in pane {pane}: {shown}. {action}");
    if summary.chars().count() <= 300 {
        summary
    } else {
        summary.chars().take(300).collect()
    }
}

pub fn show_exit_blocked(
    endpoint: &str,
    starter: &Path,
    name: &str,
    acting: Option<&str>,
    view: &Value,
    pane: &str,
    reason: &str,
) -> Result<()> {
    let summary = exit_summary(name, pane, reason);
    show(
        endpoint,
        starter,
        name,
        acting,
        view,
        exit_subject(name),
        "exit-blocked",
        summary,
    )
}

pub fn clear_exit_blocked(
    endpoint: &str,
    starter: &Path,
    name: &str,
    acting: Option<&str>,
    view: &Value,
) -> Result<()> {
    clear(
        endpoint,
        starter,
        name,
        acting,
        view,
        exit_subject(name),
        "exit-blocked-clear",
    )
}

pub fn show_live_agent(
    endpoint: &str,
    starter: &Path,
    name: &str,
    acting: Option<&str>,
    view: &Value,
    pane: &str,
    agent: &str,
) -> Result<()> {
    let summary = format!(
        "Worker {name} live agent in slot: pane {pane} still runs {agent}. Ask the pane owner to finish or exit, then run ac worker pass."
    );
    show(
        endpoint,
        starter,
        name,
        acting,
        view,
        live_subject(name),
        "live-agent",
        summary,
    )
}

pub fn clear_live_agent(
    endpoint: &str,
    starter: &Path,
    name: &str,
    acting: Option<&str>,
    view: &Value,
) -> Result<()> {
    clear(
        endpoint,
        starter,
        name,
        acting,
        view,
        live_subject(name),
        "live-agent-clear",
    )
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

#[allow(clippy::too_many_arguments)]
pub(super) fn record_exit_refusal(
    files: &StdPath,
    endpoint: &str,
    starter: &StdPath,
    name: &str,
    acting: Option<&str>,
    view: &Value,
    pane: &str,
    reason: &str,
) -> bool {
    let counter_file = files.join("exit-refusals");
    let previous: Value = fs::read_to_string(&counter_file)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(json!(null));
    let count = match (previous["reason"].as_str(), previous["count"].as_u64()) {
        (Some(old), Some(n)) if old == reason => n + 1,
        _ => {
            let _ = clear_exit_blocked(endpoint, starter, name, acting, view);
            1
        }
    };
    let _ = fs::write(
        &counter_file,
        serde_json::to_string(&json!({"reason": reason, "count": count})).unwrap_or_default(),
    );
    if count >= 3 {
        let _ = show_exit_blocked(endpoint, starter, name, acting, view, pane, reason);
        return true;
    }
    false
}

pub(super) fn clear_exit_refusals(
    files: &StdPath,
    endpoint: &str,
    starter: &StdPath,
    name: &str,
    acting: Option<&str>,
    view: &Value,
) {
    let _ = fs::remove_file(files.join("exit-refusals"));
    let _ = clear_exit_blocked(endpoint, starter, name, acting, view);
}

pub(super) fn live_in_slot(
    base: &str,
    record_cwd: &str,
    tree_display: &str,
) -> Result<Option<(String, String)>> {
    let sessions = super::overlord::sessions(base)?;
    let live = sessions.into_iter().find(|pane| {
        (pane.cwd == record_cwd || pane.cwd == tree_display)
            && pane.agent != "shell"
            && !pane.state_approx
    });
    Ok(live.map(|pane| (pane.pane, pane.agent)))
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

#[cfg(test)]
mod tests {
    use super::exit_summary;

    fn shown(reason: &str) -> String {
        exit_summary("w5", "%5", reason)
    }

    #[test]
    fn each_reason_names_the_pane_and_its_action() {
        let cases = [
            (
                "overlord: agent input is not clear",
                "Input in pane %5 is not confirmed empty",
            ),
            (
                "overlord: agent waits for an answer",
                "Answer the question in pane %5",
            ),
            (
                "overlord: agent is not idle",
                "Wait for the agent in pane %5 to be idle",
            ),
            (
                "overlord: agent state is unknown",
                "Wait for overlord to report the state of pane %5",
            ),
            (
                "overlord: agent state is a guess",
                "Wait for overlord to report the exact state of pane %5",
            ),
            (
                "overlord: agent does not report whether its input is clear",
                "ask the pane owner whether it holds a draft",
            ),
            (
                "overlord: pane is in a tmux mode",
                "Exit tmux mode in pane %5",
            ),
            (
                "overlord: pane does not run the expected session",
                "Ask the pane owner to check that pane %5 runs this session",
            ),
            (
                "overlord: pane does not run an agent",
                "Ask the pane owner to close the pane or confirm session registration",
            ),
            (
                "exit not typed",
                "Ask the pane owner to close pane %5 or confirm session registration",
            ),
        ];
        for (reason, action) in cases {
            let summary = shown(reason);
            assert!(summary.contains("%5"), "{reason}: {summary}");
            assert!(summary.contains(action), "{reason}: {summary}");
            assert!(summary.chars().count() <= 300, "{reason}: {summary}");
        }
    }

    #[test]
    fn a_new_reason_falls_back_and_a_long_one_is_truncated() {
        let summary = shown("overlord: some new tmux failure");
        assert!(summary.contains("%5"));
        assert!(summary.contains("Ask the pane owner to check pane %5"));
        assert!(summary.contains("Do not type into the pane"));
        let long = shown(&format!("overlord: {}", "x".repeat(500)));
        assert!(long.chars().count() <= 300, "{}", long.chars().count());
    }
}
