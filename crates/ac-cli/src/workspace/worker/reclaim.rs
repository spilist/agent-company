pub use super::exit_summary::exit_summary;
use super::{Result, client, fresh, slots};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

static SEQ: AtomicU64 = AtomicU64::new(0);

fn tag(prefix: &str) -> String {
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{}-{}-{}-{}", prefix, std::process::id(), nanos, seq)
}

/// Every standing row of one reporter comes from the same observe, including
/// what remains after partial retractions. Never send an unguarded clear.
pub(super) fn retract(endpoint: &str, starter: &Path, rows: &[&Value], seconds: u64) {
    let Some(sequence) = rows.first().and_then(|row| row["report_sequence"].as_u64()) else {
        return;
    };
    if rows.iter().any(|row| row["report_sequence"] != sequence) {
        return;
    }
    let subjects: Vec<_> = rows.iter().map(|row| &row["subject"]).collect();
    let request = json!({"key":tag("worker-clear"), "command":{
        "operation":"retract", "subjects":subjects, "report_sequence":sequence
    }});
    let _ = client::json_call_timed(endpoint, starter, "commands", Some(&request), seconds);
}

/// A still-held claim can clear only its own exact warnings.
pub(super) fn clear(
    endpoint: &str,
    starter: &Path,
    view: &Value,
    acting: Option<&str>,
    token: &str,
    subjects: &[String],
) {
    let mut rows: Vec<_> = subjects
        .iter()
        .filter_map(|s| fresh::row(view, acting, s))
        .collect();
    if rows.is_empty() || token.is_empty() || acting.is_none() {
        return;
    }
    let Ok(stamp) = slots::with_claim(token, |id| stamp(id, token)) else {
        return;
    };
    rows.retain(|row| row["summary"].as_str().is_some_and(|s| s.ends_with(&stamp)));
    retract(endpoint, starter, &rows, 8);
}

/// The three board subjects that name one worker, by suffix; builders and the sweep share them.
pub const SUFFIXES: [&str; 3] = [" ownerless change", " exit blocked", " live agent in slot"];

/// The claim stamp on a worker board row's summary. A row is only ours when
/// its summary ends with ` claim:{inventory}:{slot}.{generation}` for the
/// exact slot claim that emitted it; the sweep compares that stamp.
pub fn stamp(inventory: &str, token: &str) -> String {
    format!(" claim:{inventory}:{token}")
}

/// Reserve room for the complete stamp inside the 300-character limit.
fn fit(summary: &str, stamp: &str) -> String {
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
    let (slot, generation) = slots::parse_token(token)?;
    if inventory.is_empty() {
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
    let summary = fit(&summary, &slots::with_claim(token, |id| stamp(id, token))?);
    if fresh::fresh_row(view, acting, &subject, &summary) {
        return Ok(());
    }
    let version = view
        .get("own_report_sequence")
        .ok_or("Update the controller before editing a reading")?;
    let reporter = view["actor"].as_str().ok_or("Missing reporting session")?;
    if acting != Some(reporter) {
        return Err("The reporting session changed".into());
    }
    let present = fresh::row(view, acting, &subject).is_some();
    let request = json!({"key":format!("{name}-{}",tag(prefix)), "command":{
        "operation":"observe","valid_seconds":3600,
        "edit_reading":{"reporter":reporter,"report_sequence":version,"present":present},
        "readings":[{"subject":subject,"level":"attention","summary":summary}]
    }});
    client::json_call(endpoint, starter, "commands", Some(&request))?;
    Ok(())
}

pub const LIMIT_SUFFIX: &str = " free limit";

pub fn limit_subject(name: &str) -> String {
    format!("Worker {name}{LIMIT_SUFFIX}")
}

#[allow(clippy::too_many_arguments)]
pub fn show_limit_stop(
    endpoint: &str,
    key: &Path,
    name: &str,
    view: &Value,
    summary: &str,
    token: &str,
) -> Result<()> {
    show(
        endpoint,
        key,
        name,
        Some(name),
        view,
        limit_subject(name),
        "free-limit",
        summary.to_owned(),
        token,
    )
}

pub fn clear_limit_stop(endpoint: &str, key: &Path, name: &str, view: &Value) -> Result<()> {
    let subject = limit_subject(name);
    let Some(row) = fresh::row(view, Some(name), &subject) else {
        return Ok(());
    };
    let sequence = row["report_sequence"]
        .as_u64()
        .ok_or("The worker reading has no report sequence")?;
    retract_limit(endpoint, key, name, sequence)
}

pub fn limit_sequence(tx: &rusqlite::Transaction<'_>, name: &str) -> Result<Option<u64>> {
    if !tx
        .prepare("SELECT 1 FROM workspace_readings WHERE source=?1 AND subject=?2")?
        .exists([name, &limit_subject(name)])?
    {
        return Ok(None);
    }
    let sequence = crate::workspace::readings::report_sequence(tx, name)?
        .ok_or("The worker reading has no report sequence")?;
    Ok(Some(sequence))
}

pub fn retract_limit(endpoint: &str, key: &Path, name: &str, sequence: u64) -> Result<()> {
    let subject = limit_subject(name);
    let request = json!({"key":tag("limit-clear"), "command":{
        "operation":"retract","subjects":[subject],"report_sequence":sequence
    }});
    client::json_call(endpoint, key, "commands", Some(&request))?;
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

/// After revocation, read again to include any last report. A handover
/// after that read makes the revision stale, so the worker cannot reset its successor.
/// True only when the server accepted the revision; a refusal is an error.
pub(in crate::workspace::worker) fn return_to_ready(
    endpoint: &str,
    starter: &Path,
    name: &str,
    id: &Value,
    sortie: Option<&Value>,
    wait_ends: bool,
    live: Option<&dyn Fn() -> Result<bool>>,
) -> Result<bool> {
    let view = client::json_call(endpoint, starter, "state", None)?;
    let Some(task) = named(&view["journal"]["tasks"], "id", id) else {
        return Ok(false);
    };
    let current = &task["current_sortie"];
    if !matches!(task["state"]["phase"].as_str(), Some("running" | "waiting"))
        || !current.is_string()
        || sortie.is_some_and(|sortie| sortie != current)
        || !named(&task["sorties"], "id", current).is_some_and(|s| s["owner"] == name)
        || (named(&task["reports"], "sortie", current).is_some()
            && !(wait_ends && task["state"]["phase"] == "waiting"))
    {
        return Ok(false);
    }
    let thread = named(&view["threads"], "id", id).ok_or("Missing task thread")?;
    let revision = task["revisions"]
        .as_array()
        .and_then(|r| r.last())
        .ok_or("Missing task revision")?;
    let expected = &thread["basis"]["task"]["expected"];
    let command = json!({"operation":"revise","task":task["id"],"expected":expected,"title":revision["title"],"requirements":revision["requirements"],"consumer":revision["consumer"],"reason":"The worker session ended; returning the task to ready"});
    let digest = crate::storage::digest(format!("{name}\n{id}\n{expected}").as_bytes());
    let key = format!("revise-to-ready-{}", &digest[..32]);
    if !live.map_or(Ok(true), |live| live())? {
        return Ok(false);
    }
    let request = json!({"key": key, "command": command});
    client::json_call(endpoint, starter, "commands", Some(&request))?;
    Ok(true)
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

pub(super) fn held(name: &str) -> Result<(String, PathBuf, PathBuf, Value)> {
    let slots = slots::list()?;
    let mut all = slots["slots"].as_array().into_iter().flatten();
    let slot = all.find(|slot| slot["owner"] == name);
    let slot = slot.ok_or_else(|| format!("No work slot is held for worker {name}"))?;
    let tree = Path::new(slot["tree"].as_str().ok_or("Missing slot checkout")?).canonicalize()?;
    let files = super::window::control(&tree)?;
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
    files: &Path,
    endpoint: &str,
    starter: &Path,
    name: &str,
    acting: Option<&str>,
    view: &Value,
    pane: &str,
    reason: &str,
    token: &str,
) -> bool {
    let Ok(step) = slots::with_claim(token, |_| {
        let counter_file = files.join("exit-refusals");
        let previous: Value = fs::read(&counter_file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let step = super::generated::exit_refusal(
            &previous["reason"].as_str().map(str::to_owned),
            previous["count"].as_u64(),
            reason,
        );
        let _ = fs::write(
            counter_file,
            json!({"reason": reason, "count": step.count}).to_string(),
        );
        step
    }) else {
        return false;
    };
    if step.blocked {
        let _ = show_exit_blocked(endpoint, starter, name, acting, view, pane, reason, token);
    } else {
        clear(
            endpoint,
            starter,
            view,
            acting,
            token,
            &[exit_subject(name)],
        );
    }
    step.blocked
}

pub(super) fn clear_exit_refusals(
    files: &Path,
    endpoint: &str,
    starter: &Path,
    name: &str,
    acting: Option<&str>,
    view: &Value,
    token: &str,
) {
    let counter = files.join("exit-refusals");
    if counter.exists() {
        let _ = slots::with_claim(token, |_| fs::remove_file(counter));
    }
    // A previous clear may have raced a newer report, even with no counter left.
    clear(
        endpoint,
        starter,
        view,
        acting,
        token,
        &[exit_subject(name)],
    );
}

pub(super) fn live_in_slot(
    base: &str,
    record_cwd: &str,
    tree: &Path,
) -> Result<Option<(String, String)>> {
    let sessions = super::overlord::sessions(base)?;
    let live = sessions.into_iter().find(|pane| {
        (pane.cwd == record_cwd || super::window::launch_dir(tree, &pane.cwd))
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
        let fitted = fit(&long, " claim:ab12:2.7");
        assert_eq!(fitted.chars().count(), 300, "{fitted}");
        assert_eq!(stamped(&fitted), Some(("ab12".to_owned(), 2, 7)));
        // Marker-like text inside the base never counts as the stamp.
        assert_eq!(stamped("left behind claim:ab12:2.7 later"), None);
    }
}
