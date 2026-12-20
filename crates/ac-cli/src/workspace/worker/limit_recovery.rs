use super::{
    client,
    launch::{self, Pair},
    limit_stop, reclaim, rotation_generated,
};
use crate::workspace::types::WorkerLimit;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{fs, path::Path};

const STATE: &str = "free-limit.json";
const LOCK: &str = "free-limit.lock";
const CONTINUE: &str = "Continue from where you left off.";

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Saved {
    pub(super) episode: String,
    pub(super) state: String,
    pub(super) reason: String,
    condition: bool,
    #[serde(default)]
    clean: bool,
    #[serde(default)]
    had_uncertain: bool,
    #[serde(default)]
    pub(super) task: String,
    #[serde(default)]
    pub(super) stop_basis: Value,
    #[serde(default)]
    pub(super) stop_reason: String,
    #[serde(default)]
    pub(super) handoff_branch: String,
    #[serde(default)]
    pub(super) handoff_commit: String,
    #[serde(default)]
    pub(super) commented: bool,
    #[serde(default)]
    pub(super) preserved: bool,
    #[serde(default)]
    pub(super) recorded: bool,
}

pub(super) struct Context<'a> {
    pub name: &'a str,
    pub token: &'a str,
    pub files: &'a Path,
    pub endpoint: &'a str,
    pub base: &'a str,
    pub key: &'a Path,
}

pub(super) fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(180)
        .collect()
}

fn load(files: &Path) -> Saved {
    fs::read(files.join(STATE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save(ctx: &Context<'_>, state: &Saved) -> bool {
    limit_stop::save(ctx.token, ctx.files, state)
}

fn lock(files: &Path) -> Option<fs::File> {
    let file = fs::File::create(files.join(LOCK)).ok()?;
    file.try_lock().ok()?;
    Some(file)
}

pub(super) fn show_condition(ctx: &Context<'_>, state: &mut Saved, reason: &str) -> bool {
    state.reason = reason.to_owned();
    state.condition = true;
    state.clean = true;
    if !save(ctx, state) {
        return false;
    }
    let Ok(view) = client::json_call(ctx.endpoint, ctx.key, "state", None) else {
        return true;
    };
    let summary = format!("Worker {}: OpenCode free limit (429); {reason}", ctx.name);
    let _ = reclaim::show_limit_stop(
        ctx.endpoint,
        ctx.key,
        ctx.name,
        &view,
        &clean(&summary),
        ctx.token,
    );
    true
}

fn clear_board(ctx: &Context<'_>) -> bool {
    let Ok(view) = client::json_call(ctx.endpoint, ctx.key, "state", None) else {
        return false;
    };
    reclaim::clear_limit_stop(ctx.endpoint, ctx.key, ctx.name, &view).is_ok()
}

fn clear_condition(ctx: &Context<'_>, state: &mut Saved) {
    if !state.condition && state.clean {
        return;
    }
    if clear_board(ctx) {
        state.condition = false;
        state.clean = true;
    }
}

pub(super) fn release_guard(
    files: &Path,
    token: &str,
    base: &str,
    endpoint: &str,
    key: &Path,
    name: &str,
    read: impl FnOnce() -> super::Result<Option<u64>>,
) -> super::Result<fs::File> {
    let guard = lock(files).ok_or("Free-limit cleanup is busy")?;
    let mut state = load(files);
    if matches!(state.state.as_str(), "stopping" | "stopped") {
        let ctx = Context {
            name,
            token,
            files,
            endpoint,
            base,
            key,
        };
        let record: Value = serde_json::from_slice(&fs::read(files.join("worker.json"))?)?;
        limit_stop::finish_release(&ctx, &record, &mut state)
            .map_err(|error| format!("Free-limit safe stop is not complete: {error}"))?;
    }
    if let Some(sequence) = read()? {
        reclaim::retract_limit(endpoint, key, name, sequence)?;
    }
    Ok(guard)
}

fn busy_refusal(refusal: &str) -> bool {
    matches!(
        refusal,
        "overlord: agent is not idle"
            | "overlord: agent state is unknown"
            | "overlord: agent state is a guess"
            | "overlord: agent waits for an answer"
            | "overlord: pane is in a tmux mode"
    )
}

pub(super) fn note_says(
    mut says: String,
    standing: super::generated::Standing,
    note: Option<String>,
    pre_limit: bool,
) -> String {
    if pre_limit {
        says = "Look: OpenCode hit the free limit before take; no exit was typed".to_owned();
    }
    if let Some(note) = note
        && (pre_limit
            || matches!(
                standing,
                super::generated::Standing::Stalled | super::generated::Standing::Finished
            ))
    {
        says = format!("{says}; OpenCode free limit (429): {note}");
    }
    says
}

pub(super) fn settle_absent(ctx: &Context<'_>) -> Option<String> {
    let _guard = lock(ctx.files)?;
    let mut state = load(ctx.files);
    if !matches!(state.state.as_str(), "stopping" | "stopped") {
        return None;
    }
    let record = match fs::read(ctx.files.join("worker.json")) {
        Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) {
            Ok(record) => record,
            Err(_) => return Some(state.reason.clone()),
        },
        Err(_) => return Some(state.reason.clone()),
    };
    let _ = limit_stop::finish_release(ctx, &record, &mut state);
    Some(state.reason.clone())
}

pub(super) fn stopping(files: &Path) -> bool {
    matches!(load(files).state.as_str(), "stopping" | "stopped")
}

pub(super) fn cleanup(ctx: &Context<'_>) {
    let Some(_guard) = lock(ctx.files) else {
        return;
    };
    let mut state = load(ctx.files);
    if matches!(state.state.as_str(), "stopping" | "stopped") {
        return;
    }
    if !state.clean || state.condition {
        clear_condition(ctx, &mut state);
        let _ = save(ctx, &state);
    }
}

pub(super) fn authorize(
    view: &Value,
    task: &str,
    sortie: Option<&str>,
    name: &str,
) -> std::result::Result<(), &'static str> {
    let task_row = reclaim::named(&view["journal"]["tasks"], "id", &json!(task))
        .ok_or("the worker task is no longer present")?;
    if let Some(sortie) = sortie {
        if task_row["state"]["phase"] != "running" || task_row["current_sortie"] != json!(sortie) {
            return Err("the worker task or take changed before recovery");
        }
        let sortie_row = reclaim::named(&task_row["sorties"], "id", &json!(sortie))
            .ok_or("the worker take is no longer present")?;
        if sortie_row["owner"] != json!(name) {
            return Err("the worker take owner changed before recovery");
        }
        if sortie_row["basis"]["revision"] != task_row["state"]["revision"]
            || sortie_row["basis"]["generation"] != task_row["state"]["generation"]
        {
            return Err("the worker task or take changed before recovery");
        }
    } else if task_row["state"]["phase"] != "ready" || !task_row["current_sortie"].is_null() {
        return Err("the worker task or take changed before recovery");
    }
    let target = json!({"kind":"task","id":task});
    let route = view["threads"]
        .as_array()
        .and_then(|rows| rows.iter().find(|thread| thread["target"] == target))
        .ok_or("the task route is no longer present")?;
    if route["session"] != json!(name) {
        return Err("the task route changed before recovery");
    }
    let grant = reclaim::named(&view["grants"], "id", &json!(format!("{name}-grant")))
        .ok_or("the worker grant is no longer present")?;
    if !grant["revoked_at"].is_null() {
        return Err("the worker grant was revoked before recovery");
    }
    Ok(())
}

fn ready(
    ctx: &Context<'_>,
    record: &Value,
    pane: &super::overlord::Pane,
    limit: &WorkerLimit,
    sortie: &Value,
    episode: &str,
) -> std::result::Result<(Pair, launch::Credit), &'static str> {
    if record["agent"] != "opencode" {
        return Err("the worker is not an OpenCode worker");
    }
    if record.get("go_fallback").is_none() {
        return Err("no automatic Go fallback is recorded for this start");
    }
    if record["go_fallback"] != true {
        return Err("Go fallback was not selected for this start");
    }
    if record.get("entry_go_fallback").is_none() {
        return Err("Go was not recorded at entry");
    }
    if record["entry_go_fallback"] != true {
        return Err("Go was not enabled at entry");
    }
    let pair = Pair::parse(
        record["model"].as_str().unwrap_or_default(),
        record["go_model"].as_str().unwrap_or_default(),
    )
    .map_err(|_| "no automatic OpenCode model pair is recorded")?;
    if pane.agent != "opencode"
        || pane.session_id.as_deref() != Some(limit.provider_session.as_str())
    {
        return Err("the pane no longer runs the recorded OpenCode session");
    }
    let binding: ac_agents::account::Binding =
        serde_json::from_value(record["account_binding"].clone())
            .map_err(|_| "no automatic OpenCode login is recorded")?;
    let snapshot = super::overlord::quotas(ctx.base).ok();
    let view = client::json_call(ctx.endpoint, ctx.key, "state", None)
        .map_err(|_| "the workspace state could not be read before recovery")?;
    let task = record["task"].as_str().ok_or("the worker has no task")?;
    authorize(&view, task, sortie["id"].as_str(), ctx.name)?;
    binding
        .verify(super::rotation::PROVIDER_KEYS)
        .map_err(|_| "the OpenCode login no longer matches the start")?;
    let credit = launch::go_credit(&binding, snapshot.as_ref());
    if !binding.record_free_exhausted(
        limit.failed_at,
        &limit.provider_session,
        limit.after_seq,
        episode,
    ) {
        return Err("the field free-limit observation could not be saved before recovery");
    }
    let capabilities = super::overlord::capabilities(ctx.base)
        .map_err(|_| "the installed Overlord capabilities could not be read before recovery")?;
    if capabilities["delivery_model"].as_bool() != Some(true) {
        return Err(
            "the installed Overlord does not support OpenCode model switches; restart or upgrade it",
        );
    }
    if capabilities["delivery_restore_model"].as_bool() != Some(true) {
        return Err(
            "the installed Overlord cannot restore a model after refused continuation; restart or upgrade it",
        );
    }
    Ok((pair, credit))
}

fn free_limit(
    ctx: &Context<'_>,
    record: &Value,
    pane: &super::overlord::Pane,
    limit: &WorkerLimit,
    sortie: &Value,
    state: &mut Saved,
) -> String {
    let episode = match sortie["id"].as_str() {
        Some(id) => limit.notice_key(id),
        None => {
            let seed = format!(
                "pretake:{}:{}:{}:{}",
                record["task"].as_str().unwrap_or_default(),
                limit.provider_session,
                limit.kind,
                limit.after_seq
            );
            format!("worker-limit-{}", crate::storage::digest(seed.as_bytes()))
        }
    };
    if matches!(state.state.as_str(), "stopping" | "stopped") {
        if state.episode != episode {
            return "The active take or limit changed. Keep this worker for review.".into();
        }
        return state.reason.clone();
    }
    if state.episode != episode {
        clear_condition(ctx, state);
        let condition = state.condition;
        *state = Saved {
            episode: episode.clone(),
            state: "pending".into(),
            condition,
            ..Default::default()
        };
    }
    if state.state == "done" {
        clear_condition(ctx, state);
        return state.reason.clone();
    }
    if state.state == "failed" {
        show_condition(ctx, state, &state.reason.clone());
        return state.reason.clone();
    }
    if let Ok(caps) = super::overlord::capabilities(ctx.base)
        && limit_stop::no_live_switch(&caps)
    {
        return limit_stop::stop_unswitchable(ctx, record, pane, limit, sortie, state, &episode);
    }
    let (pair, credit) = match ready(ctx, record, pane, limit, sortie, &episode) {
        Ok(values) => values,
        Err(reason) => {
            state.state = "blocked".into();
            state.reason = format!("Go fallback unavailable: {reason}");
            show_condition(ctx, state, &state.reason.clone());
            return state.reason.clone();
        }
    };
    if !rotation_generated::free_limit_fallback(
        true,
        record["entry_go_fallback"] == true,
        credit.positive,
        credit.at_ms,
        credit.now,
        credit.reset,
    ) {
        let reason = if credit.reason.is_empty() {
            "Go reading is not fresh and positive"
        } else {
            credit.reason
        };
        state.state = "blocked".into();
        state.reason = format!("Go fallback unavailable: {reason}");
        show_condition(ctx, state, &state.reason.clone());
        return state.reason.clone();
    }
    let retrying = state.had_uncertain;
    state.state = "uncertain".into();
    state.had_uncertain = true;
    let pending = "Go fallback outcome is unknown; the same request will be retried".to_owned();
    if !show_condition(ctx, state, &pending) {
        return "Go fallback unavailable: the recovery state could not be saved; no request was sent"
            .to_owned();
    }
    let (provider, model) = pair.go_ref();
    let free = pair.free_ref();
    let session = limit.provider_session.as_str();
    match super::overlord::switch_and_resume(
        ctx.base,
        &pane.pane,
        super::overlord::SwitchAndResume {
            session,
            id: &episode,
            text: CONTINUE,
            model: (provider, model),
            restore: free,
        },
    ) {
        Ok(None) => {
            state.state = "done".into();
            state.reason = format!("switched to {} and queued continuation", pair.go);
            clear_condition(ctx, state);
            state.reason.clone()
        }
        Ok(Some(refusal)) if retrying && busy_refusal(&refusal) => {
            state.state = "uncertain".into();
            state.had_uncertain = true;
            state.reason =
                "Go fallback outcome is unknown; the agent is busy and the same request will be retried"
                    .to_owned();
            let _ = show_condition(ctx, state, &state.reason.clone());
            state.reason.clone()
        }
        Ok(Some(refusal)) => {
            state.state = "failed".into();
            state.reason = format!("Go fallback refused: {}", clean(&refusal));
            let _ = show_condition(ctx, state, &state.reason.clone());
            state.reason.clone()
        }
        Err(_) => {
            state.state = "uncertain".into();
            state.had_uncertain = true;
            state.reason = pending;
            let _ = show_condition(ctx, state, &state.reason.clone());
            state.reason.clone()
        }
    }
}

pub(super) fn observe(
    ctx: &Context<'_>,
    record: &Value,
    sortie: &Value,
    pane: &super::overlord::Pane,
    limit: Option<WorkerLimit>,
) -> Option<String> {
    let Some(limit) = limit.filter(|limit| limit.kind == "free_limit") else {
        cleanup(ctx);
        return None;
    };
    let _guard = lock(ctx.files)?;
    let mut state = load(ctx.files);
    let note = free_limit(ctx, record, pane, &limit, sortie, &mut state);
    let _ = save(ctx, &state);
    Some(note)
}

#[cfg(test)]
#[path = "limit_recovery_tests.rs"]
mod tests;
