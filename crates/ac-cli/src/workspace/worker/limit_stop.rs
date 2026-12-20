use super::{
    client,
    launch::{self, Pair},
    limit_recovery::{Context, Saved, authorize, clean, show_condition},
    overlord, reclaim, rotation_generated, window,
};
use crate::workspace::types::WorkerLimit;
use serde_json::{Value, json};
use std::{fs, io::Write, path::Path, process::Command};

pub(super) fn no_live_switch(caps: &Value) -> bool {
    caps["delivery_model"].as_bool() != Some(true)
        && caps["delivery_restore_model"].as_bool() != Some(true)
        && overlord::delivers(caps, "opencode") == Some(false)
        && ac_agents::worker::worker("opencode")
            .is_some_and(|worker| overlord::observes(caps, worker))
}

fn git(tree: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(tree)
        .args(["-c", "user.name=ac", "-c", "user.email=ac@localhost"])
        .args(args)
        .output()
        .map_err(|error| format!("git could not run: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn branch_name(name: &str, episode: &str) -> String {
    let digest = crate::storage::digest(format!("{name}:{episode}").as_bytes());
    format!("worker/{name}-limit-{}", &digest[..12])
}

pub(super) fn preserve_work(
    tree: &Path,
    name: &str,
    episode: &str,
    reason: &str,
) -> Result<Option<(String, String)>, String> {
    let current = git(tree, &["symbolic-ref", "--quiet", "--short", "HEAD"]).ok();
    let base = branch_name(name, episode);
    let dirty = crate::slots::uncommitted(tree).map_err(|error| error.to_string())?;
    let unreferenced = crate::slots::unreferenced(tree).map_err(|error| error.to_string())?;
    if dirty.is_empty() && !unreferenced {
        if let Some(current) =
            current.filter(|branch| branch == &base || branch.starts_with(&format!("{base}-")))
        {
            let commit = git(tree, &["rev-parse", "HEAD"])?;
            return Ok(Some((current, commit)));
        }
        return Ok(None);
    }
    // A blanket add would overwrite a separately staged version.
    if !git(tree, &["diff", "--cached", "--name-only"])?.is_empty() {
        return Err("save staged work separately before resuming".into());
    }
    let head = git(tree, &["rev-parse", "HEAD"])?;
    let mut branch = base.clone();
    let mut existing = git(
        tree,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ],
    )
    .ok();
    let mut suffix = 1;
    while let Some(commit) = existing.clone() {
        if commit == head && current.as_deref() == Some(branch.as_str()) {
            break;
        }
        suffix += 1;
        branch = format!("{base}-{suffix}");
        existing = git(
            tree,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("refs/heads/{branch}"),
            ],
        )
        .ok();
    }
    match existing {
        None => {
            git(tree, &["checkout", "-b", &branch])?;
        }
        Some(commit) if dirty.is_empty() => return Ok(Some((branch, commit))),
        Some(_) => {}
    }
    git(tree, &["add", "-A"])?;
    if !dirty.is_empty() {
        git(
            tree,
            &[
                "commit",
                "--quiet",
                "-m",
                &format!("Preserve work from stopped worker {name}: {reason}"),
            ],
        )?;
    }
    let commit = git(tree, &["rev-parse", "HEAD"])?;
    Ok(Some((branch, commit)))
}

fn comment_key(name: &str, episode: &str) -> String {
    let digest = crate::storage::digest(format!("{name}:{episode}").as_bytes());
    format!("stop-{}", &digest[..32])
}

fn publish_comment(
    ctx: &Context<'_>,
    task: &str,
    episode: &str,
    reason: &str,
    branch: &str,
    commit: &str,
    recorded: bool,
) -> Result<(), String> {
    if task.is_empty() {
        return Err("the stopped worker has no task for its handoff comment".into());
    }
    let handoff = if commit.is_empty() {
        String::new()
    } else {
        format!(
            " Preserved work on branch {branch} at commit {commit}; continue it through the task conversation or the supported repair path."
        )
    };
    let field = if recorded {
        "Safe stop recorded the field reading after the same-device login was verified."
    } else {
        "No field reading was recorded because the current login or automatic binding was not verified."
    };
    let body = format!(
        "OpenCode free limit (429) was observed for worker {} on this host. {}. {} The agent exited. This stop made no paid model request.{}",
        ctx.name, reason, field, handoff
    );
    let request = json!({
        "key": comment_key(ctx.name, episode),
        "command": {"operation": "comment", "thread": task, "body": body}
    });
    client::json_call(ctx.endpoint, ctx.key, "commands", Some(&request))
        .map(|_| ())
        .map_err(|error| format!("the stop handoff comment could not be published: {error}"))
}

pub(super) fn save(token: &str, files: &Path, state: &Saved) -> bool {
    let Ok(bytes) = serde_json::to_vec(state) else {
        return false;
    };
    let path = files.join("free-limit.json");
    if fs::metadata(&path).is_ok_and(|metadata| metadata.permissions().readonly()) {
        return false;
    }
    crate::slots::with_claim(token, |_| {
        let staged = files.join(format!(".free-limit.{}.tmp", std::process::id()));
        let mut file = fs::File::create(&staged)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        fs::rename(&staged, &path)
    })
    .is_ok_and(|result| result.is_ok())
}

pub(super) fn publish_saved(ctx: &Context<'_>, state: &mut Saved) -> Result<(), String> {
    if state.commented {
        return Ok(());
    }
    publish_comment(
        ctx,
        &state.task,
        &state.episode,
        &state.stop_reason,
        &state.handoff_branch,
        &state.handoff_commit,
        state.recorded,
    )?;
    state.commented = true;
    if !save(ctx.token, ctx.files, state) {
        return Err("the stop handoff state could not be saved".into());
    }
    Ok(())
}

pub(super) fn recorded_pane_live(ctx: &Context<'_>, record: &Value) -> Result<bool, String> {
    if record["pane"].as_str().is_none() {
        return Ok(false);
    }
    let child = fs::read_to_string(ctx.files.join("agent"))
        .ok()
        .filter(|_| window::exit_status(ctx.files).is_none());
    let panes = overlord::sessions(ctx.base).map_err(|error| error.to_string())?;
    let ours = |p: &&overlord::Pane| {
        let shell = json!(p.pid) == record["pid"] && json!(p.started) == record["started"];
        json!(p.pane) == record["pane"] && (shell || Some(p.pid.to_string()) == child)
    };
    let cwd = record["cwd"].as_str().ok_or("Missing launch directory")?;
    if panes
        .iter()
        .any(|p| p.cwd == cwd || window::launch_dir(Path::new(cwd), &p.cwd))
        || panes.iter().find(ours).is_some()
    {
        return Ok(true);
    }
    if panes.iter().any(|pane| json!(pane.pane) == record["pane"]) {
        return Err("the recorded pane changed before the safe stop".into());
    }
    Ok(false)
}

fn ensure_preserved(ctx: &Context<'_>, record: &Value, state: &mut Saved) -> Result<(), String> {
    if state.preserved {
        return Ok(());
    }
    let tree = record["cwd"].as_str().unwrap_or_default();
    match preserve_work(
        Path::new(tree),
        ctx.name,
        &state.episode,
        &clean(&state.stop_reason),
    ) {
        Ok(Some((branch, commit))) => {
            state.handoff_branch = branch;
            state.handoff_commit = commit;
        }
        Ok(None) => {
            state.handoff_branch.clear();
            state.handoff_commit.clear();
        }
        Err(error) => {
            return Err(format!(
                "safe stop could not preserve work: {}",
                clean(&error)
            ));
        }
    }
    state.preserved = true;
    if !save(ctx.token, ctx.files, state) {
        return Err("the preserved-work state could not be saved".into());
    }
    Ok(())
}

fn stop_basis(view: &Value, task: &str) -> Value {
    let Some(row) = reclaim::named(&view["journal"]["tasks"], "id", &json!(task)) else {
        return Value::Null;
    };
    let route = reclaim::named(&view["threads"], "id", &json!(task));
    json!({
        "sortie": row["current_sortie"],
        "revision": row["state"]["revision"],
        "generation": row["state"]["generation"],
        "route": route.map(|r| &r["generation"])
    })
}

fn still_current(ctx: &Context<'_>, state: &Saved) -> Result<bool, String> {
    let view = client::json_call(ctx.endpoint, ctx.key, "state", None)
        .map_err(|_| "Cannot confirm the task before handoff")?;
    let task = reclaim::named(&view["journal"]["tasks"], "id", &json!(state.task))
        .ok_or("Missing task before handoff")?;
    let expected = &state.stop_basis["sortie"];
    if task["state"]["phase"] == "reported"
        && expected.is_string()
        && reclaim::named(&task["reports"], "sortie", expected)
            .is_some_and(|r| r["actor"] == ctx.name)
    {
        return Ok(false);
    }
    if state.stop_basis.is_null() || stop_basis(&view, &state.task) != state.stop_basis {
        return Err("Task, take or route changed. Review the current owner before cleanup.".into());
    }
    authorize(&view, &state.task, expected.as_str(), ctx.name)?;
    Ok(true)
}

pub(super) fn finish_release(
    ctx: &Context<'_>,
    record: &Value,
    state: &mut Saved,
) -> Result<(), String> {
    if window::exit_status(ctx.files).is_none() {
        return Err("Save unsent input and quit the agent so enter can record its exit.".into());
    }
    if recorded_pane_live(ctx, record)? {
        return Err("A pane is still live. Keep the slot until it exits.".into());
    }
    if !still_current(ctx, state)? {
        // A report won. Ordinary cleanup already checks for unsaved work.
        return Ok(());
    }
    if let Err(error) = ensure_preserved(ctx, record, state) {
        show_condition(ctx, state, &error);
        return Err(error);
    }
    if !still_current(ctx, state)? {
        return Ok(());
    }
    publish_saved(ctx, state)?;
    state.state = "stopped".into();
    if !save(ctx.token, ctx.files, state) {
        return Err("the stopped state could not be saved".into());
    }
    Ok(())
}

fn stop_reason(
    record: &Value,
    binding: &ac_agents::account::Binding,
    pair: &std::result::Result<Pair, &'static str>,
    credit: Option<&launch::Credit>,
) -> String {
    let unavailable = if let Err(error) = pair {
        Some(error.to_string())
    } else if record.get("go_fallback").is_none() {
        Some("no automatic Go fallback is recorded for this start".to_owned())
    } else if record["go_fallback"] != true {
        Some("Go fallback was not selected for this start".to_owned())
    } else if record.get("entry_go_fallback").is_none() {
        Some("Go was not recorded at entry".to_owned())
    } else if record["entry_go_fallback"] != true {
        Some("Go was not enabled at entry".to_owned())
    } else if let Err(error) = binding.verify(super::rotation::PROVIDER_KEYS) {
        Some(format!(
            "the OpenCode login no longer matches the start ({error})"
        ))
    } else if let Some(credit) = credit {
        if !rotation_generated::free_limit_fallback(
            true,
            record["entry_go_fallback"] == true,
            credit.positive,
            credit.at_ms,
            credit.now,
            credit.reset,
        ) {
            Some(if credit.reason.is_empty() {
                "Go reading is not fresh and positive".to_owned()
            } else {
                credit.reason.to_owned()
            })
        } else {
            None
        }
    } else {
        Some("no automatic OpenCode login is recorded".to_owned())
    };
    match unavailable {
        Some(reason) => format!("Go fallback unavailable: {reason}"),
        None => "Go-first start requires a fresh positive reading at entry".to_owned(),
    }
}

pub(super) fn stop_unswitchable(
    ctx: &Context<'_>,
    record: &Value,
    pane: &super::overlord::Pane,
    limit: &WorkerLimit,
    sortie: &Value,
    state: &mut Saved,
    episode: &str,
) -> String {
    let blocked = |state: &mut Saved, reason: String| {
        state.state = "blocked".into();
        state.reason = reason;
        let shown = state.reason.clone();
        show_condition(ctx, state, &shown);
        state.reason.clone()
    };
    if record["agent"] != "opencode"
        || pane.agent != "opencode"
        || pane.session_id.as_deref() != Some(limit.provider_session.as_str())
    {
        return blocked(
            state,
            "Go fallback unavailable: the pane no longer runs the recorded OpenCode session".into(),
        );
    }
    let Ok(view) = client::json_call(ctx.endpoint, ctx.key, "state", None) else {
        return blocked(
            state,
            "Go fallback unavailable: the workspace state could not be read before safe stop"
                .into(),
        );
    };
    let Some(task) = record["task"].as_str() else {
        return blocked(
            state,
            "Go fallback unavailable: the worker has no task".into(),
        );
    };
    if let Err(reason) = authorize(&view, task, sortie["id"].as_str(), ctx.name) {
        return blocked(state, format!("Go fallback unavailable: {reason}"));
    }
    let binding: std::result::Result<ac_agents::account::Binding, _> =
        serde_json::from_value(record["account_binding"].clone());
    let pair = Pair::parse(
        record["model"].as_str().unwrap_or_default(),
        record["go_model"].as_str().unwrap_or_default(),
    )
    .map_err(|_| "no automatic OpenCode model pair is recorded");
    let snapshot = super::overlord::quotas(ctx.base).ok();
    state.task = task.to_owned();
    state.stop_basis = stop_basis(&view, task);
    if !matches!(still_current(ctx, state), Ok(true)) {
        // Do not send an idle observation from the old take after a report.
        state.state = "stopping".into();
        state.reason = "The task changed while checking Go. Review the current owner.".into();
        state.stop_reason = state.reason.clone();
        return state.reason.clone();
    }
    let credit = binding.as_ref().ok().and_then(|binding| {
        if binding.verify(super::rotation::PROVIDER_KEYS).is_err() {
            return None;
        }
        if !binding.record_free_exhausted(
            limit.failed_at,
            &limit.provider_session,
            limit.after_seq,
            episode,
        ) {
            return None;
        }
        Some(launch::go_credit(binding, snapshot.as_ref()))
    });
    let credit_ref = credit.as_ref();
    let reason = match &binding {
        Err(_) => "No automatic OpenCode login is recorded".to_owned(),
        Ok(binding) if binding.verify(super::rotation::PROVIDER_KEYS).is_err() => "The OpenCode login no longer matches the start".to_owned(),
        Ok(_) if credit_ref.is_none() && record["account_binding"].is_object() => "no in-conversation OpenCode model switch on this host; the field free-limit observation could not be saved; keeping the worker for retry".to_owned(),
        Ok(binding) => stop_reason(record, binding, &pair, credit_ref),
    };
    if credit_ref.is_none()
        && binding
            .as_ref()
            .is_ok_and(|binding| binding.verify(super::rotation::PROVIDER_KEYS).is_ok())
    {
        return blocked(state, reason);
    }
    if state.state != "stopping" && state.state != "stopped" {
        state.stop_reason = reason.clone();
        state.state = "stopping".into();
        state.commented = false;
        state.preserved = false;
        state.recorded = credit_ref.is_some();
        state.handoff_branch.clear();
        state.handoff_commit.clear();
        let reason =
            format!("Owner: copy unsent text and quit the agent, keep the pane open. {reason}");
        if !show_condition(ctx, state, &reason) {
            return "safe stop unavailable: the recovery state could not be saved".to_owned();
        }
    }
    state.reason.clone()
}

pub(super) fn enter_setup(
    record: &mut Value,
    binding: Option<&ac_agents::account::Binding>,
    snapshot: Option<&Value>,
    tree: &Path,
    files: &Path,
) -> super::Result<(ac_agents::Start, Option<Pair>, Option<Value>)> {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64);
    if binding.is_some_and(|binding| binding.free_exhausted_today(now_ms)) {
        record["free_exhausted"] = json!(true);
    } else {
        record["free_exhausted"] = Value::Null;
    }
    let pair = if record["agent"] == "opencode" && !record["account_binding"].is_null() {
        Some(
            Pair::parse(
                record["model"].as_str().unwrap_or_default(),
                record["go_model"].as_str().unwrap_or_default(),
            )
            .map_err(|error| {
                format!("This automatic OpenCode start has no valid model pair: {error}")
            })?,
        )
    } else {
        None
    };
    let config = launch::entry_config(binding, pair.as_ref(), record, snapshot);
    let go_first = config.as_ref().is_some_and(|config| {
        config["enabled_providers"]
            .as_array()
            .is_some_and(|providers| providers.len() == 1 && providers[0] == "opencode-go")
    });
    if pair.is_some() && record["free_exhausted"] == true && !go_first {
        let reason = binding
            .map(|b| launch::go_credit(b, snapshot).reason)
            .filter(|r| !r.is_empty())
            .unwrap_or("no verified Go fallback was selected");
        return Err(format!("OpenCode free limit reached. Cannot start because {reason}.").into());
    }
    let (start, pair) = launch::begin(record, tree, files, Some(go_first))?;
    Ok((start, pair, config))
}
