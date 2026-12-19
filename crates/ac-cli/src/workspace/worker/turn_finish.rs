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
