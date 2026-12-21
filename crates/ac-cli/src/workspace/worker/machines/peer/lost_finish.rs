use super::{Result, Value, json, reclaim, slots};
use std::path::Path;

pub(super) fn release(
    error: Box<dyn std::error::Error>,
    exited_and_gone: bool,
    (name, tree, record): (&str, &Path, &Value),
    base: &str,
    finish: impl FnOnce() -> Result<()>,
) -> Result<Value> {
    let key_deleted = error
        .to_string()
        .contains("valid workspace access credential");
    let cwd = record["cwd"].as_str().unwrap_or_default();
    if !key_deleted
        || !exited_and_gone
        || reclaim::live_in_slot(base, cwd, tree)?.is_some()
        || !slots::uncommitted(tree)?.is_empty()
    {
        return Err(error);
    }
    finish()?;
    Ok(json!({"name":name,"task":record["task"],"act":"release",
        "says":"The controller had already finished this worker; its slot is released"}))
}
