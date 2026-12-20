use super::super::super::client;
use super::{Result, Selected, seat_settings, select_impl, setting};
use ac_agents::worker::worker;
use std::path::Path;

pub(crate) fn select_reviewer(
    store: &Path,
    base: &str,
    endpoint: &str,
    key: &Path,
) -> Result<Selected> {
    let view = client::call(endpoint, key, "state", None)?;
    let entries: Vec<String> = serde_json::from_value(view["seat"]["skip"].clone())
        .ok()
        .ok_or("Workspace state did not carry the seat skip list")?;
    let skip = seat_settings::Settings::from_entries(entries)
        .skipped_here(|| seat_settings::here(base))?;
    select_impl(store, base, &|| Ok(skip.clone()), setting(), |agent| {
        worker(agent).is_some_and(|spec| spec.reviewer())
    })
}
