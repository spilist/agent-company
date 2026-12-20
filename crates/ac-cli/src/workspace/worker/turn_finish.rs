use super::{Result, client, credentials, reclaim, slots, turn, turn_run::output};
use serde_json::{Value, json};
use std::fs;

pub(super) fn cleanup_authority(ctx: &turn::Ctx<'_>, task: &str) -> Result<()> {
    let view = ctx.view(task)?;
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
        &json!(format!("{}-turn-grant", ctx.name)),
    )
    .is_some_and(|grant| grant["revoked_at"].is_null())
    {
        ctx.admin_call(
            format!("{}-turn-revoke", ctx.name),
            json!({"operation":"revoke","grant":format!("{}-turn-grant", ctx.name),
                "reason":"The turn worker session ended"}),
        )?;
    }
    if let Ok(path) = credentials::path(ctx.store, Some(ctx.name)) {
        let _ = fs::remove_file(path);
    }
    Ok(())
}

pub(super) fn surface_failure(ctx: &turn::Ctx<'_>, record: &mut Value) -> Result<()> {
    if record["failure_comment"].is_string() {
        return Ok(());
    }
    let task = record["task"].as_str().unwrap_or_default();
    let body = format!(
        "Turn worker {} stopped before completing its turn: {}. The task is still held by this worker and needs main's action.",
        ctx.name,
        record["error"].as_str().unwrap_or("turn interrupted")
    );
    let request = json!({
        "key": format!("{}-turn-failed-{}", ctx.name, record["turn"].as_u64().unwrap_or(0)),
        "command": {"operation":"comment","thread":task,"body":body}
    });
    let receipt = client::json_call(ctx.endpoint, ctx.key, "commands", Some(&request))?;
    if let Some(id) = receipt["result"]["comment"].as_str() {
        record["failure_comment"] = json!(id);
        turn::save(ctx.store, ctx.name, record)?;
    }
    Ok(())
}

pub(super) fn interrupt(ctx: &turn::Ctx<'_>, record: &mut Value, error: String) -> Result<bool> {
    record["pid"] = Value::Null;
    record["start_ticks"] = Value::Null;
    record["owner_pid"] = Value::Null;
    record["owner_start"] = Value::Null;
    record["error"] = json!(error);
    record["interrupted"] = json!(true);
    let retry = record["retries"].as_u64().unwrap_or(0) == 0;
    record["retries"] = json!(1);
    record["status"] = json!(if retry { "interrupted" } else { "failed" });
    turn::save(ctx.store, ctx.name, record)?;
    let _ = turn::release_clean_slot(ctx, record)?;
    if !retry {
        surface_failure(ctx, record)?;
    }
    Ok(retry)
}

pub(super) fn task_phase(view: &Value, task: &str, name: &str) -> (String, bool) {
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

fn turn_error(exec: &super::turn_exec::Exec, no_session: bool) -> Option<String> {
    let mut error = exec.error.clone();
    if exec.timed_out {
        error.get_or_insert_with(|| "turn process exceeded the time limit".to_owned());
    } else if error.is_none() {
        if let Some(code) = exec.exit.filter(|code| *code != 0) {
            error = Some(format!("turn CLI exited with status {code}"));
        } else if exec.exit.is_none() {
            error = Some("turn CLI ended without an exit status".to_owned());
        } else if no_session {
            error = Some("turn CLI produced no session id".to_owned());
        }
    }
    error
}

pub(super) fn finish_turn(
    ctx: &turn::Ctx<'_>,
    record: &mut Value,
    task: &str,
    turn_no: u64,
    observed: Option<String>,
    exec: super::turn_exec::Exec,
) -> Result<Value> {
    if let Some(session) = observed.or(exec.session.clone()) {
        record["provider_session"] = json!(session);
    }
    let error = turn_error(&exec, record["provider_session"].is_null());
    record["tokens"] = exec.tokens;
    record["result"] = exec.result.clone().map_or(Value::Null, Value::String);
    record["exit"] = exec.exit.map_or(Value::Null, |code| json!(code));
    record["pid"] = Value::Null;
    record["start_ticks"] = Value::Null;
    record["error"] = error.clone().map_or(Value::Null, Value::String);
    let view = ctx.view(task)?;
    let (phase, owner) = task_phase(&view, task, ctx.name);
    if phase == "ready" && !owner && error.is_some() {
        record["turn"] = json!(turn_no);
        record["status"] = json!("failed");
        record["interrupted"] = json!(false);
        record["retries"] = json!(0);
        record["in_flight"] = json!([]);
        turn::save(ctx.store, ctx.name, record)?;
        cleanup_authority(ctx, task)?;
        let released = turn::release_clean_slot(ctx, record)?;
        return Ok(output(
            "failed",
            "look",
            format!(
                "Look: turn start failed: {}{}",
                error.as_deref().unwrap_or("turn failed"),
                if released { " (slot released)" } else { "" }
            ),
            record,
        ));
    }
    if matches!(
        phase.as_str(),
        "reported" | "accepted" | "cancelled" | "gone" | "ready"
    ) {
        record["turn"] = json!(turn_no);
        record["interrupted"] = json!(false);
        record["retries"] = json!(0);
        turn::commit_acks(record, &view, ctx.name);
        record["in_flight"] = json!([]);
        return finish(ctx, task, record);
    }
    let pending_now = turn::pending_comments(&view, task, ctx.name, &record["seen"], true);
    let acked_mid = pending_now.iter().any(|entry| {
        view["comments"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|c| c["id"] == entry["id"])
            .is_some_and(|c| {
                c["acknowledged_by"]
                    .as_array()
                    .is_some_and(|list| list.iter().any(|v| v == ctx.name))
            })
    });
    let had_work = !record["in_flight"].as_array().is_some_and(|a| a.is_empty()) || acked_mid;
    let waited =
        turn::wait_count(&view, ctx.name) > record["waits_before"].as_u64().unwrap_or(0) as usize;
    let unreported_wait = phase == "waiting" && !waited;
    if error.is_some() || (had_work && (phase == "running" || unreported_wait)) {
        let message =
            error.unwrap_or_else(|| "turn CLI exited before reporting or waiting".to_owned());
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
        return Ok(output(
            "interrupted",
            "wait",
            format!(
                "Waiting: turn worker {} resumes its interrupted turn",
                ctx.name
            ),
            record,
        ));
    }
    record["turn"] = json!(turn_no);
    record["interrupted"] = json!(false);
    record["retries"] = json!(0);
    turn::commit_acks(record, &view, ctx.name);
    record["in_flight"] = json!([]);
    record["status"] = json!("between");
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

pub(super) fn finish(ctx: &turn::Ctx<'_>, task: &str, record: &mut Value) -> Result<Value> {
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
    cleanup_authority(ctx, task)?;
    let fresh = ctx.view(task)?;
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

#[cfg(test)]
mod tests {
    use super::super::turn_exec::Exec;
    use super::*;
    use serde_json::json;

    fn exec(error: Option<&str>, timed_out: bool, exit: Option<i32>) -> Exec {
        Exec {
            session: None,
            tokens: json!({}),
            result: None,
            exit,
            timed_out,
            error: error.map(str::to_owned),
        }
    }

    #[test]
    fn an_earlier_collector_error_wins_over_the_timeout_error() {
        assert_eq!(
            turn_error(
                &exec(Some("turn output exceeds the limit"), true, Some(1)),
                false
            ),
            Some("turn output exceeds the limit".to_owned())
        );
        assert_eq!(
            turn_error(&exec(None, true, None), false),
            Some("turn process exceeded the time limit".to_owned())
        );
        assert_eq!(
            turn_error(&exec(None, false, Some(3)), false),
            Some("turn CLI exited with status 3".to_owned())
        );
    }
}
