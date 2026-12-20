use super::Result;
use super::launch::{PI_MODEL, model, plain};

pub(super) fn named_model_value(worker: &ac_agents::worker::Worker, value: &str) -> Result<String> {
    if worker.name == "pi" && value != PI_MODEL {
        return Err(format!("Pi is pinned to {PI_MODEL}; refusing model {value}").into());
    }
    if !plain(value) {
        return Err(format!("Invalid model for {}", worker.name).into());
    }
    Ok(value.to_owned())
}

pub(super) fn named_model(
    worker: &ac_agents::worker::Worker,
    explicit: Option<&str>,
    entry_model: Option<&str>,
) -> Result<Option<String>> {
    if explicit.is_some() || entry_model.is_none() {
        return model(worker, explicit);
    }
    let value = entry_model.unwrap();
    Ok(Some(named_model_value(worker, value)?))
}

pub(super) fn direct_model(
    worker: &ac_agents::worker::Worker,
    named: bool,
    explicit: Option<&str>,
    entry_model: Option<&str>,
) -> Result<Option<String>> {
    if worker.name == "opencode" && explicit.is_none() {
        return Ok(None);
    }
    if worker.name == "opencode" && named {
        return Err("OpenCode direct starts do not accept --model in this slice; omit MODEL or use the CLI-scoped pair".into());
    }
    named_model(worker, explicit, entry_model)
}
