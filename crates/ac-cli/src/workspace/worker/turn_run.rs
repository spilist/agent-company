use super::{Result, client, credentials, reclaim, slots, turn, turn_exec};
use serde_json::{Value, json};
use std::{fs, path::Path};

fn output(standing: &str, act: &str, says: String, record: &Value) -> Value {
    json!({
        "task": record["task"], "agent": record["agent"], "mode": "turn",
        "standing": standing, "act": act, "says": says,
        "turn": record["turn"], "session": record["provider_session"],
        "log": record["log"], "error": record["error"],
    })
}

fn task_phase(view: &Value, task: &str, name: &str) -> (String, bool) {
    let Some(doc) = reclaim::named(&view["journal"]["tasks"], "id", &json!(task)) else {
        return ("gone".into(), false);
    };
    let phase = doc["state"]["phase"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let owner = reclaim::named(&doc["sorties"], "id", &doc["current_sortie"])
        .is_some_and(|sortie| sortie["owner"] == name);
    (phase, owner)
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
    let grant = reclaim::named(&view["grants"], "id", &json!(format!("{}-grant", ctx.name)));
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

fn finish(ctx: &turn::Ctx<'_>, task: &str, record: &mut Value) -> Result<Value> {
    let view = ctx.view(task)?;
    let held = reclaim::held(ctx.name).ok();
    if let Some((_, ref tree, _, _)) = held
        && !slots::uncommitted(tree)?.is_empty()
    {
        record["status"] = json!("left_work");
        turn::save(ctx.store, ctx.name, record)?;
        return Ok(output(
            "left_work",
            "look",
            format!(
                "Look: worker {} reported with uncommitted work in its slot",
                ctx.name
            ),
            record,
        ));
    }
    for thread in view["threads"].as_array().into_iter().flatten() {
        if thread["session"] != json!(ctx.name) {
            continue;
        }
        let command = json!({
            "operation":"return_thread", "thread":thread["id"],
            "generation":thread["generation"], "session":ctx.name
        });
        let digest = crate::storage::digest(thread["id"].as_str().unwrap_or_default().as_bytes());
        let key = format!(
            "{}-turn-return-{}-{}",
            ctx.name,
            &digest[..16],
            thread["generation"]
        );
        let request = json!({"key":key.clone(),"command":command});
        if client::json_call(ctx.endpoint, ctx.key, "commands", Some(&request)).is_err() {
            let now = ctx.view(task)?;
            let still = now["threads"]
                .as_array()
                .is_some_and(|threads| threads.iter().any(|t| t["session"] == json!(ctx.name)));
            if still {
                return Err("Returning the worker conversation failed".into());
            }
        }
    }
    let fresh = ctx.view(task)?;
    if reclaim::named(
        &fresh["grants"],
        "id",
        &json!(format!("{}-grant", ctx.name)),
    )
    .is_some_and(|grant| grant["revoked_at"].is_null())
    {
        ctx.admin_call(
            format!("{}-turn-revoke", ctx.name),
            json!({"operation":"revoke","grant":format!("{}-grant", ctx.name),
                "reason":"The turn worker session ended"}),
        )?;
    }
    let held = reclaim::held(ctx.name).ok();
    if let Some((token, tree, _, _)) = &held {
        turn::update_branch(record, tree)?;
        super::reclaim::clear(
            ctx.endpoint,
            ctx.key,
            &fresh,
            Some(ctx.acting),
            token,
            &[
                super::reclaim::subject(ctx.name),
                super::reclaim::exit_subject(ctx.name),
                super::reclaim::live_subject(ctx.name),
            ],
        );
    }
    if let Ok(path) = credentials::path(ctx.store, Some(ctx.name)) {
        let _ = fs::remove_file(path);
    }
    if let Some((token, _, _, _)) = held {
        slots::release(&token, false)?;
    }
    let _ = fs::remove_file(turn::record_path(ctx.store, ctx.name));
    let _ = fs::remove_file(turn::pid_path(ctx.store, ctx.name));
    Ok(output(
        "released",
        "release",
        format!("Ended: the turn worker {} released its slot", ctx.name),
        record,
    ))
}

pub(super) fn drive(ctx: &turn::Ctx<'_>, record: &mut Value, _fresh_start: bool) -> Result<Value> {
    let task = record["task"]
        .as_str()
        .ok_or("Turn record has no task")?
        .to_owned();
    let agent = record["agent"]
        .as_str()
        .ok_or("Turn record has no agent")?
        .to_owned();
    if matches!(record["status"].as_str(), Some("running" | "starting"))
        && let Some(pid) = record["pid"].as_u64()
    {
        let start = record["start_ticks"].as_str();
        if turn_exec::pid_alive(pid as u32, start) {
            return Ok(output(
                "working",
                "wait",
                format!("Waiting: turn process {pid} is running"),
                record,
            ));
        }
        record["status"] = json!("between");
        record["pid"] = Value::Null;
        record["error"] = json!("previous turn process ended before cleanup");
        turn::save(ctx.store, ctx.name, record)?;
    }
    let mut view = ctx.view(&task)?;
    turn::commit_acks(record, &view, ctx.name);
    let pending = turn::pending_comments(&view, &task, ctx.name, &record["seen"]);
    let (phase, owner) = task_phase(&view, &task, ctx.name);
    let first = record["turn"].as_u64().unwrap_or(0) == 0;
    let terminal = matches!(
        phase.as_str(),
        "reported" | "accepted" | "cancelled" | "gone"
    ) || (phase == "ready" && !first)
        || (!owner && matches!(phase.as_str(), "running" | "waiting"));
    if terminal {
        return finish(ctx, &task, record);
    }
    if pending.is_empty() && !first {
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
    let token = slot["token"].as_str().unwrap_or_default().to_owned();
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
    record["in_flight"] = json!(
        pending
            .iter()
            .map(|e| json!({"id":e["id"],"digest":e["digest"]}))
            .collect::<Vec<_>>()
    );
    record["status"] = json!("starting");
    record["pid"] = Value::Null;
    record["start_ticks"] = Value::Null;
    record["error"] = Value::Null;
    turn::save(ctx.store, ctx.name, record)?;
    let pid_file = turn::pid_path(ctx.store, ctx.name);
    let _ = fs::remove_file(&pid_file);
    let resume = record["provider_session"].as_str().map(str::to_owned);
    let mut launch = turn_exec::spawn(
        &binding,
        &agent,
        profile.as_deref(),
        model.as_deref(),
        &tree,
        &instruction,
        resume.as_deref(),
        provider_key.as_ref(),
        &pid_file,
    )?;
    record["pid"] = json!(launch.pid);
    record["start_ticks"] = json!(launch.start);
    record["status"] = json!("running");
    turn::save(ctx.store, ctx.name, record)?;
    turn_exec::release(&mut launch)?;
    let log_path = record["log"].as_str().unwrap_or_default().to_owned();
    let mut observed = record["provider_session"].as_str().map(str::to_owned);
    let mut on_session = |session: &str| -> Result<()> {
        if let Some(old) = &observed {
            if old != session {
                return Err(format!("The turn resumed a different session {session}").into());
            }
            credentials::key(ctx.store, Some(ctx.name))?;
            return Ok(());
        }
        ensure_worker(ctx, &task, &agent, session)?;
        observed = Some(session.to_owned());
        record["provider_session"] = json!(session);
        turn::save(ctx.store, ctx.name, record)?;
        Ok(())
    };
    let exec = turn_exec::collect(
        launch,
        turn::turn_seconds(),
        Path::new(&log_path),
        &mut on_session,
    )?;
    let _ = fs::remove_file(&pid_file);
    if let Some(session) = observed.or(exec.session.clone()) {
        record["provider_session"] = json!(session);
    }
    record["turn"] = json!(turn_no);
    record["tokens"] = exec.tokens;
    record["result"] = exec.result.clone().map_or(Value::Null, Value::String);
    record["exit"] = exec.exit.map_or(Value::Null, |code| json!(code));
    record["error"] = exec.error.clone().map_or(Value::Null, Value::String);
    record["status"] = json!("between");
    record["pid"] = Value::Null;
    record["start_ticks"] = Value::Null;
    if exec.timed_out {
        record["error"] = json!("turn process exceeded the time limit");
    }
    view = ctx.view(&task)?;
    turn::commit_acks(record, &view, ctx.name);
    record["in_flight"] = json!([]);
    let (phase, _) = task_phase(&view, &task, ctx.name);
    if matches!(
        phase.as_str(),
        "reported" | "accepted" | "cancelled" | "gone" | "ready"
    ) {
        return finish(ctx, &task, record);
    }
    let _ = token;
    let released = turn::release_clean_slot(ctx, record)?;
    if phase == "waiting" {
        record["status"] = json!("waiting");
        turn::save(ctx.store, ctx.name, record)?;
        return Ok(output(
            "waiting",
            "wait",
            format!(
                "Waiting: turn {turn_no} ended with a wait{}",
                if released { " (slot released)" } else { "" }
            ),
            record,
        ));
    }
    record["status"] = json!("between");
    turn::save(ctx.store, ctx.name, record)?;
    Ok(output(
        "between",
        "wait",
        format!(
            "Waiting: turn {turn_no} ended{} (session {})",
            if released {
                ", slot released"
            } else {
                ", slot kept"
            },
            record["provider_session"].as_str().unwrap_or("pending")
        ),
        record,
    ))
}
