use super::{
    Result, client, credentials, reclaim, turn, turn_exec,
    turn_finish::{cleanup_authority, finish, finish_turn, interrupt, surface_failure, task_phase},
};
use serde_json::{Value, json};
use std::fs::File;
use std::{fs, path::Path};

fn fail_turn(
    ctx: &turn::Ctx<'_>,
    record: &mut Value,
    error: String,
    launch: Option<&mut turn_exec::Launch>,
) {
    if let Some(launch) = launch {
        turn_exec::terminate(launch);
    }
    record["status"] = json!("failed");
    record["pid"] = Value::Null;
    record["start_ticks"] = Value::Null;
    record["owner_pid"] = Value::Null;
    record["owner_start"] = Value::Null;
    record["error"] = json!(error);
    let _ = turn::save(ctx.store, ctx.name, record);
    let _ = turn::release_clean_slot(ctx, record);
}

pub(super) fn output(standing: &str, act: &str, says: String, record: &Value) -> Value {
    json!({
        "task": record["task"], "agent": record["agent"], "mode": "turn",
        "standing": standing, "act": act, "says": says,
        "turn": record["turn"], "session": record["provider_session"],
        "log": record["log"], "error": record["error"],
    })
}

fn ensure_worker(ctx: &turn::Ctx<'_>, task: &str, agent: &str, session: &str) -> Result<()> {
    let view = ctx.view(task)?;
    match reclaim::named(&view["sessions"], "id", &json!(ctx.name)) {
        Some(found) => {
            if found["engine"] != agent || found["provider_session"] != session {
                return Err("The registered worker session does not match the turn session".into());
            }
        }
        None => {
            ctx.admin_call(
                format!("{}-turn-register", ctx.name),
                json!({"operation":"register","session":ctx.name,"engine":agent,
                    "provider_session":session,"label":ctx.name}),
            )?;
        }
    }
    let view = ctx.view(task)?;
    let grant = reclaim::named(
        &view["grants"],
        "id",
        &json!(format!("{}-turn-grant", ctx.name)),
    );
    if grant.is_none_or(|value| !value["revoked_at"].is_null()) {
        let source = reclaim::source(&view, &json!(task))?;
        ctx.admin_call(
            format!("{}-turn-grant", ctx.name),
            json!({"operation":"grant","session":ctx.name,
                "scope":{"kind":"target","key":format!("task:{task}")},
                "capabilities":["work"],"source":source,
                "reason":"Started as a turn worker for this task"}),
        )?;
    }
    let view = ctx.view(task)?;
    let thread = reclaim::conversation(&view, &json!(task), ctx.name)?;
    if thread["session"] != json!(ctx.name) {
        let request = json!({"key":format!("{}-turn-assign", ctx.name), "command":{
            "operation":"assign","thread":thread["id"],
            "generation":thread["generation"],
            "expected":thread["basis"]["task"]["expected"],
            "session":ctx.name,"reason":"Started as a turn worker for this task"}});
        client::json_call(ctx.endpoint, ctx.key, "commands", Some(&request))?;
    }
    credentials::key(ctx.store, Some(ctx.name))?;
    Ok(())
}

fn base_prompt(
    ctx: &turn::Ctx<'_>,
    view: &Value,
    task: &str,
    tree: &Path,
    files: &Path,
) -> Result<String> {
    let slug = reclaim::repository(view, &json!(task))?;
    let ac = std::env::current_exe()?;
    let ac = ac.display();
    let worker_key = credentials::path(ctx.store, Some(ctx.name))?;
    let key = worker_key.display();
    let head = format!(
        "You are worker session {} of the workspace of the repository checked out at {}, started for task {} in non-interactive turn mode. AC is `{ac}`, ENDPOINT is `{}`, KEY is {key} and TASK is {task}.\nWait until the file {key} exists; it is your credential file. Write request files in {}.\nFollow the checkout's own AGENTS.md (or README) for how to work, verify and publish, and keep your work inside {} and any slot you claim: no other checkout is yours.\n`AC workspace task ENDPOINT KEY TASK` is the consistent workspace snapshot narrowed to TASK. Use `AC workspace apply ENDPOINT KEY FILE` for take, comment, report, wait and acknowledge. After taking TASK and again immediately before reporting, refresh task; read and acknowledge every new message on TASK's thread. Take TASK if not taken, do the work, then report or wait on its conversation.\n",
        ctx.name,
        tree.display(),
        task,
        ctx.endpoint,
        files.display(),
        tree.display(),
    );
    Ok(format!(
        "{head}{}\nThis is non-interactive turn mode: there is no tmux pane. Work in this one process. Use your KEY to call ac. If you need a new message or correction, or when you have reported or waited, end the turn; ac will resume the same CLI session for a new message. Acknowledge each new main/commander message with your own KEY before acting on it.\n",
        super::window::prompt_tail(view, task, &slug, None)
    ))
}

fn correction_text(pending: &[Value]) -> String {
    let mut text = String::new();
    for entry in pending {
        text.push_str(&format!(
            "\n--- message {} from {} (digest {}) ---\n{}\n",
            entry["id"].as_str().unwrap_or_default(),
            entry["actor"].as_str().unwrap_or_default(),
            entry["digest"].as_str().unwrap_or_default(),
            entry["body"].as_str().unwrap_or_default()
        ));
    }
    text
}

fn prepare_prompt(
    ctx: &turn::Ctx<'_>,
    view: &Value,
    task: &str,
    tree: &Path,
    files: &Path,
    pending: &[Value],
    turn_no: u64,
) -> Result<std::path::PathBuf> {
    let mut prompt = base_prompt(ctx, view, task, tree, files)?;
    if !pending.is_empty() {
        let thread = turn::task_thread(view, task)
            .and_then(|t| t["id"].as_str())
            .unwrap_or(task);
        prompt.push_str(&format!(
            "\nNew messages from main/commander since your last turn (thread {thread}). Acknowledge each one with operation acknowledge using thread, comment id and digest from this list, then apply it and continue the task:\n{}\n",
            correction_text(pending)
        ));
        for entry in pending {
            if let (Some(id), Some(digest)) = (entry["id"].as_str(), entry["digest"].as_str()) {
                prompt.push_str(&format!(
                    "acknowledge: {{\"operation\":\"acknowledge\",\"thread\":\"{thread}\",\"comment\":\"{id}\",\"digest\":\"{digest}\"}}\n"
                ));
            }
        }
    }
    let path = files.join(format!("turn-{turn_no}.txt"));
    fs::write(&path, prompt)?;
    Ok(path)
}

pub(super) fn drive(
    ctx: &turn::Ctx<'_>,
    record: &mut Value,
    _fresh_start: bool,
    lock: File,
) -> Result<Value> {
    let task = record["task"]
        .as_str()
        .ok_or("Turn record has no task")?
        .to_owned();
    let agent = record["agent"]
        .as_str()
        .ok_or("Turn record has no agent")?
        .to_owned();
    let status = record["status"].as_str().unwrap_or_default();
    let owner_alive = record["owner_pid"]
        .as_u64()
        .is_some_and(|pid| turn_exec::pid_alive(pid as u32, record["owner_start"].as_str()));
    if matches!(status, "running" | "starting") && owner_alive {
        return Ok(output(
            "working",
            "wait",
            format!(
                "Waiting: turn owner {} is driving this turn",
                record["owner_pid"]
            ),
            record,
        ));
    }
    if record["status"] == "failed" && record["interrupted"].as_bool() == Some(true) {
        let _ = surface_failure(ctx, record);
        return Ok(output(
            "failed",
            "look",
            format!(
                "Look: turn worker {} stopped before completing its turn: {} (task still held, needs main action)",
                ctx.name,
                record["error"].as_str().unwrap_or("turn interrupted")
            ),
            record,
        ));
    }
    if matches!(status, "running" | "starting") {
        let interrupted_error = if let Some(pid) = record["pid"].as_u64() {
            let start = record["start_ticks"].as_str();
            if turn_exec::pid_alive(pid as u32, start) {
                let started = record["started_ms"].as_u64().unwrap_or(0);
                let expired = started > 0
                    && turn::now_ms().saturating_sub(started)
                        >= turn::turn_seconds().saturating_mul(1000);
                if expired {
                    turn_exec::kill_group_pid(pid as u32);
                    Some("previous turn process exceeded the time limit".to_owned())
                } else {
                    return Ok(output(
                        "working",
                        "wait",
                        format!("Waiting: turn process {pid} is running"),
                        record,
                    ));
                }
            } else {
                Some("previous turn process ended before cleanup".to_owned())
            }
        } else {
            Some("previous turn launcher ended before recording a pid".to_owned())
        };
        if let Some(message) = interrupted_error {
            record["pid"] = Value::Null;
            record["start_ticks"] = Value::Null;
            record["owner_pid"] = Value::Null;
            record["owner_start"] = Value::Null;
            let recovery = ctx.view(&task)?;
            let pending_now =
                turn::pending_comments(&recovery, &task, ctx.name, &record["seen"], true);
            if !pending_now.is_empty()
                || !record["in_flight"].as_array().is_some_and(|a| a.is_empty())
            {
                if !interrupt(ctx, record, message.clone())? {
                    return Ok(output(
                        "failed",
                        "look",
                        format!(
                            "Look: turn worker {} stopped before completing its turn: {} (task still held, needs main action)",
                            ctx.name, message
                        ),
                        record,
                    ));
                }
            } else {
                record["error"] = json!(message);
                record["status"] = json!("between");
                turn::save(ctx.store, ctx.name, record)?;
            }
        }
    }
    if record["status"] == "failed" && record["interrupted"].as_bool() == Some(true) {
        let _ = surface_failure(ctx, record);
        return Ok(output(
            "failed",
            "look",
            format!(
                "Look: turn worker {} stopped before completing its turn: {} (task still held, needs main action)",
                ctx.name,
                record["error"].as_str().unwrap_or("turn interrupted")
            ),
            record,
        ));
    }
    let view = ctx.view(&task)?;
    let interrupted = record["status"] == "interrupted";
    let pending = turn::pending_comments(&view, &task, ctx.name, &record["seen"], interrupted);
    let (phase, owner) = task_phase(&view, &task, ctx.name);
    let first = record["turn"].as_u64().unwrap_or(0) == 0;
    if record["status"] == "failed" && pending.is_empty() && phase == "ready" {
        cleanup_authority(ctx, &task)?;
        turn::release_clean_slot(ctx, record)?;
        turn::save(ctx.store, ctx.name, record)?;
        return Ok(output(
            "failed",
            "look",
            format!(
                "Look: turn worker {} failed: {}",
                ctx.name,
                record["error"].as_str().unwrap_or("start failed")
            ),
            record,
        ));
    }
    let terminal = matches!(
        phase.as_str(),
        "reported" | "accepted" | "cancelled" | "gone"
    ) || (phase == "ready" && !first)
        || (!owner && matches!(phase.as_str(), "running" | "waiting"));
    if terminal {
        return finish(ctx, &task, record);
    }
    if pending.is_empty() && !first && !interrupted {
        if phase == "waiting" {
            let released = turn::release_clean_slot(ctx, record)?;
            record["status"] = json!("waiting");
            turn::save(ctx.store, ctx.name, record)?;
            return Ok(output(
                "waiting",
                "wait",
                format!(
                    "Waiting: turn worker {} waits for a new message{}",
                    ctx.name,
                    if released { " (slot released)" } else { "" }
                ),
                record,
            ));
        }
        let released = turn::release_clean_slot(ctx, record)?;
        record["status"] = json!("between");
        turn::save(ctx.store, ctx.name, record)?;
        return Ok(output(
            "between",
            "wait",
            format!(
                "Waiting: turn worker {} rests between turns{}",
                ctx.name,
                if released { " (slot released)" } else { "" }
            ),
            record,
        ));
    }
    let slot =
        turn::slot_claim(ctx, record)?.ok_or("No work slot is held or free for the turn worker")?;
    let tree = slot["tree"]
        .as_str()
        .map(std::path::PathBuf::from)
        .ok_or("No slot tree")?;
    let files = slot["files"]
        .as_str()
        .map(std::path::PathBuf::from)
        .ok_or("No slot files")?;
    fs::create_dir_all(&files)?;
    fs::write(
        files.join("worker.json"),
        json!({"task":task,"agent":agent,"mode":"turn","turn":true,"request":format!("turn-{}",ctx.name)}).to_string(),
    )?;
    let turn_no = record["turn"].as_u64().unwrap_or(0) + 1;
    let prompt_path = prepare_prompt(ctx, &view, &task, &tree, &files, &pending, turn_no)?;
    let instruction = format!(
        "Read the file {} and do what it says.",
        prompt_path.display()
    );
    let binding: ac_agents::account::Binding =
        serde_json::from_value(record["account_binding"].clone())?;
    binding.verify(turn::PROVIDER_KEYS)?;
    let provider_key = binding.verified_provider_key(turn::PROVIDER_KEYS)?;
    let profile = record["profile"].as_str().map(str::to_owned);
    let model = record["model"].as_str().map(str::to_owned);
    if !interrupted {
        record["retries"] = json!(0);
    }
    record["interrupted"] = json!(false);
    record["in_flight"] = json!(
        pending
            .iter()
            .map(|e| json!({"id":e["id"],"digest":e["digest"]}))
            .collect::<Vec<_>>()
    );
    record["waits_before"] = json!(turn::wait_count(&view, ctx.name));
    record["status"] = json!("starting");
    record["pid"] = Value::Null;
    record["start_ticks"] = Value::Null;
    record["owner_pid"] = json!(std::process::id());
    record["owner_start"] = json!(turn_exec::process_start(std::process::id()));
    record["started_ms"] = json!(turn::now_ms());
    record["error"] = Value::Null;
    turn::save(ctx.store, ctx.name, record)?;
    let pid_file = turn::pid_path(ctx.store, ctx.name);
    let _ = fs::remove_file(&pid_file);
    let resume = record["provider_session"].as_str().map(str::to_owned);
    let mut launch = match turn_exec::spawn(
        &binding,
        &agent,
        profile.as_deref(),
        model.as_deref(),
        &tree,
        &instruction,
        resume.as_deref(),
        provider_key.as_ref(),
        &pid_file,
    ) {
        Ok(launch) => launch,
        Err(error) => {
            fail_turn(ctx, record, error.to_string(), None);
            return Err(error);
        }
    };
    record["pid"] = json!(launch.pid);
    record["start_ticks"] = json!(launch.start);
    record["status"] = json!("running");
    if let Err(error) = turn::save(ctx.store, ctx.name, record) {
        fail_turn(ctx, record, error.to_string(), Some(&mut launch));
        return Err(error);
    }
    if let Err(error) = turn_exec::release(&mut launch) {
        fail_turn(ctx, record, error.to_string(), Some(&mut launch));
        return Err(error);
    }
    drop(lock);
    let log_path = record["log"].as_str().unwrap_or_default().to_owned();
    let mut observed = record["provider_session"].as_str().map(str::to_owned);
    let mut on_session = |session: &str| -> Result<()> {
        if let Some(old) = &observed
            && old != session
        {
            return Err(format!("The turn resumed a different session {session}").into());
        }
        if record["provider_session"].is_null() {
            record["provider_session"] = json!(session);
            turn::save(ctx.store, ctx.name, record)?;
        }
        ensure_worker(ctx, &task, &agent, session)?;
        observed = Some(session.to_owned());
        Ok(())
    };
    let exec = match turn_exec::collect(
        launch,
        turn::turn_seconds(),
        Path::new(&log_path),
        &mut on_session,
    ) {
        Ok(exec) => exec,
        Err(error) => {
            fail_turn(ctx, record, error.to_string(), None);
            return Err(error);
        }
    };
    let _ = fs::remove_file(&pid_file);
    let _lock = match turn::lock_worker(ctx.store, ctx.name) {
        Ok(lock) => lock,
        Err(error) => {
            fail_turn(ctx, record, error.to_string(), None);
            return Err(error);
        }
    };
    record["owner_pid"] = Value::Null;
    record["owner_start"] = Value::Null;
    if let Err(error) = turn::save(ctx.store, ctx.name, record) {
        fail_turn(ctx, record, error.to_string(), None);
        return Err(error);
    }
    finish_turn(ctx, record, &task, turn_no, observed, exec)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        os::unix::process::CommandExt,
        process::{Command, Stdio},
        time::Duration,
    };

    #[test]
    fn fail_turn_clears_ownership_fields_and_terminates_its_launch() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("worker-turns")).unwrap();
        let key = dir.path().join("starter.key");
        fs::write(&key, "starter:secret").unwrap();
        let ctx = turn::Ctx {
            store: dir.path(),
            endpoint: "http://127.0.0.1:1/agent-company",
            key: &key,
            admin: dir.path().join("administration.key"),
            acting: "starter",
            name: "w-fail",
        };
        let mut command = Command::new("/bin/sleep");
        command
            .arg("10")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command.process_group(0);
        let child = command.spawn().unwrap();
        let pid = child.id();
        let mut launch = turn_exec::Launch {
            child,
            pid,
            start: turn_exec::process_start(pid),
        };
        let mut record = json!({
            "name":"w-fail","task":"t","status":"running",
            "pid":pid,"start_ticks":"tick","owner_pid":1234,"owner_start":"owner-tick",
            "error":null,
        });
        fail_turn(
            &ctx,
            &mut record,
            "collect failed".into(),
            Some(&mut launch),
        );
        let saved: Value =
            serde_json::from_slice(&fs::read(dir.path().join("worker-turns/w-fail.json")).unwrap())
                .unwrap();
        assert_eq!(saved["status"], "failed");
        assert_eq!(saved["error"], "collect failed");
        assert!(saved["pid"].is_null() && saved["start_ticks"].is_null());
        assert!(saved["owner_pid"].is_null() && saved["owner_start"].is_null());
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while turn_exec::process_start(pid).is_some() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            turn_exec::process_start(pid).is_none(),
            "launch child must be reaped"
        );
    }
}
