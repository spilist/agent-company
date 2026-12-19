use super::Result;
use super::roster::{Entry, Requested, configured, enabled_for_binding};
use super::rotation::{PROVIDER_KEYS, usage_unreadable};
use super::{rotation_generated, seat};
use ac_agents::account::Binding;

pub(super) fn bare_binding(
    agent: &str,
    profile: Option<&str>,
    worker_name: &str,
) -> Result<Binding> {
    let binding = Binding::discover_profile(agent, profile, PROVIDER_KEYS)?;
    let unreadable = usage_unreadable(&binding);
    let listed = unreadable
        && configured(&seat::agents_path()?)?.is_some_and(|entries| {
            enabled_for_binding(
                &entries,
                worker_name,
                agent,
                binding.account(),
                binding.route().map(|route| route.profile.as_str()),
            )
        });
    if !rotation_generated::bare_admits(unreadable, listed) {
        return Err(format!(
            "Refused: another provider bills the {agent} profile, so ac cannot read its usage, and no enabled {agent} entry of this machine's worker-agents.json names the account `ac worker list` prints here; nothing was started"
        )
        .into());
    }
    Ok(binding)
}

/// A direct start of an explicit named entry requires that enabled entry's account and profile
/// before any checkout, record or slot claim, even when usage is readable.
pub(super) fn named_entry_binding(entry: &Entry) -> Result<Binding> {
    if !entry.enabled {
        return Err(format!(
            "Refused: named worker {} is disabled in this machine's worker-agents.json; nothing was started",
            entry.name
        )
        .into());
    }
    let binding = Binding::discover_profile(&entry.agent, entry.profile.as_deref(), PROVIDER_KEYS)?;
    let listed = enabled_for_binding(
        std::slice::from_ref(entry),
        &entry.name,
        &entry.agent,
        binding.account(),
        binding.route().map(|route| route.profile.as_str()),
    );
    if !rotation_generated::named_admits(listed) {
        return Err(format!(
            "Refused: the {} login does not match the enabled named worker {}'s configured account or profile; nothing was started",
            entry.agent, entry.name
        )
        .into());
    }
    Ok(binding)
}

pub(super) fn direct_binding(
    chosen: Option<&Requested>,
    automatic: bool,
    requested_agent: &str,
    requested_profile: Option<&str>,
    requested_worker: &str,
) -> Result<Option<Binding>> {
    if automatic {
        return Ok(None);
    }
    if let Some(entry) = chosen
        .and_then(|chosen| chosen.matched.as_ref())
        .filter(|entry| entry.explicit_name)
    {
        return named_entry_binding(entry).map(Some);
    }
    if ac_agents::account::start_binds_its_login_profile(requested_agent, requested_profile)? {
        return bare_binding(requested_agent, requested_profile, requested_worker).map(Some);
    }
    Ok(None)
}
