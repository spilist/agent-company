pub use super::exit_summary::exit_summary;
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

/// The claim stamp on a worker board row's summary. A row is only ours when
/// its summary ends with ` claim:{inventory}:{slot}.{generation}` for the
/// exact slot claim that emitted it; the sweep compares that stamp.
pub fn stamp(inventory: &str, token: &str) -> String {
    format!(" claim:{inventory}:{token}")
}

/// The summary as it stands on the board: the stamp at the end, the base
/// counted to fit the 300-character limit. Without a stamp the summary is
/// the bare text, which the sweep then never retracts.
fn fit(summary: &str, stamp: Option<&str>) -> String {
    let Some(stamp) = stamp else {
        return summary.to_owned();
    };
    let keep = 300usize.saturating_sub(stamp.chars().count());
    let mut base: String = summary.chars().take(keep).collect();
    base.push_str(stamp);
    base
}

/// The trailing stamp of a summary, if any: `(inventory, slot, generation)`.
/// Only the exact trailing suffix counts, so marker-like text inside a
/// changed file's path never proves the row's claim.
pub fn stamped(summary: &str) -> Option<(String, usize, u64)> {
    let rest = summary.rsplit_once(" claim:").map(|(_, tail)| tail)?;
    let (inventory, token) = rest.split_once(':')?;
    let (slot, generation) = token.split_once('.')?;
    let slot: usize = slot.parse().ok()?;
    let generation: u64 = generation.parse().ok()?;
    if slot == 0 || inventory.is_empty() {
        return None;
    }
    Some((inventory.to_owned(), slot, generation))
}

pub fn subject(name: &str) -> String {
    format!("Worker {name}{}", SUFFIXES[0])
}

pub fn exit_subject(name: &str) -> String {
    format!("Worker {name}{}", SUFFIXES[1])
}

pub fn live_subject(name: &str) -> String {
    format!("Worker {name}{}", SUFFIXES[2])
}

#[allow(clippy::too_many_arguments)]
pub fn show_ownerless(
    endpoint: &str,
    starter: &Path,
    name: &str,
    acting: Option<&str>,
    view: &Value,
    tree: &Path,
    token: &str,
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
        token,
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
    token: &str,
) -> Result<()> {
    let inventory = slots::inventory()?;
    let row_stamp = inventory
        .as_deref()
        .filter(|_| !token.is_empty())
        .map(|inventory| stamp(inventory, token));
    let summary = fit(&summary, row_stamp.as_deref());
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

#[allow(clippy::too_many_arguments)]
pub fn show_exit_blocked(
    endpoint: &str,
    starter: &Path,
    name: &str,
    acting: Option<&str>,
    view: &Value,
    pane: &str,
    reason: &str,
    token: &str,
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
        token,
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

#[allow(clippy::too_many_arguments)]
pub fn show_live_agent(
    endpoint: &str,
    starter: &Path,
    name: &str,
    acting: Option<&str>,
    view: &Value,
    pane: &str,
    agent: &str,
    token: &str,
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
        token,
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

/// After revocation, read again to include any last report. A handover
/// after that read makes the revision stale, so the worker cannot reset its successor.
pub(super) fn return_to_ready(
    endpoint: &str,
    starter: &Path,
    name: &str,
    id: &Value,
) -> Result<()> {
    let view = client::json_call(endpoint, starter, "state", None)?;
    let Some(task) = named(&view["journal"]["tasks"], "id", id) else {
        return Ok(());
    };
    let current = &task["current_sortie"];
    if !matches!(task["state"]["phase"].as_str(), Some("running" | "waiting"))
        || !current.is_string()
        || !named(&task["sorties"], "id", current).is_some_and(|s| s["owner"] == name)
        || named(&task["reports"], "sortie", current).is_some()
    {
        return Ok(());
    }
    let thread = named(&view["threads"], "id", id).ok_or("Missing task thread")?;
    let revision = task["revisions"]
        .as_array()
        .and_then(|r| r.last())
        .ok_or("Missing task revision")?;
    let command = json!({"operation":"revise","task":task["id"],"expected":thread["basis"]["task"]["expected"],"title":revision["title"],"requirements":revision["requirements"],"consumer":revision["consumer"],"reason":"The worker session ended; returning the task to ready"});
    client::json_call(
        endpoint,
        starter,
        "commands",
        Some(&json!({"key": format!("{name}-revise-to-ready"), "command": command})),
    )?;
    Ok(())
}

/// Returns every conversation routed to NAME, read fresh, to the current main as KEY.
/// A route that moved before this read is someone else's and is left alone.
pub(super) fn return_threads(endpoint: &str, key: &Path, name: &str) -> Result<()> {
    let view = client::json_call(endpoint, key, "state", None)?;
    for thread in view["threads"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|thread| thread["session"] == name)
    {
        let thread_id = thread["id"]
            .as_str()
            .ok_or("Conversation has no identity")?;
        let generation = thread["generation"]
            .as_u64()
            .ok_or("Conversation has no generation")?;
        let command = json!({"operation":"return_thread","thread":thread_id,"generation":generation,"session":name});
        let digest = crate::storage::digest(thread_id.as_bytes());
        let request = json!({"key":format!("{name}-return-{}-{generation}", &digest[..16]),"acting":null,"command":command});
        client::acting_call(endpoint, key, None, "commands", Some(&request))?;
    }
    Ok(())
}

/// A worker already running during upgrade keeps its original control directory.
pub(super) fn control(tree: &Path) -> Result<PathBuf> {
    let work = tree.join(".worker");
    let private = work.join(".ac");
    Ok(
        if private.is_dir() && private.join("worker.json").try_exists()? {
            private
        } else {
            work
        },
    )
}

pub(super) fn held(name: &str) -> Result<(String, PathBuf, PathBuf, Value)> {
    let slots = slots::list()?;
    let mut all = slots["slots"].as_array().into_iter().flatten();
    let slot = all.find(|slot| slot["owner"] == name);
    let slot = slot.ok_or_else(|| format!("No work slot is held for worker {name}"))?;
    let tree = PathBuf::from(slot["tree"].as_str().unwrap_or_default());
    let files = control(&tree)?;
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
pub(in crate::workspace) fn repository(view: &Value, task: &Value) -> Result<String> {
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
    token: &str,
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
        let _ = show_exit_blocked(endpoint, starter, name, acting, view, pane, reason, token);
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
    #[test]
    fn the_stamp_round_trips_and_fit_stays_at_300() {
        use super::{fit, stamp, stamped};
        assert_eq!(stamp("ab12", "2.7"), " claim:ab12:2.7");
        assert_eq!(
            stamped("blocked claim:ab12:2.7"),
            Some(("ab12".to_owned(), 2, 7))
        );
        assert_eq!(stamped("blocked"), None);
        let long = "x".repeat(400);
        let fitted = fit(&long, Some(" claim:ab12:2.7"));
        assert_eq!(fitted.chars().count(), 300, "{fitted}");
        assert_eq!(stamped(&fitted), Some(("ab12".to_owned(), 2, 7)));
        // Marker-like text inside the base never counts as the stamp.
        assert_eq!(stamped("left behind claim:ab12:2.7 later"), None);
        assert_eq!(fit("plain", None), "plain");
    }
}
