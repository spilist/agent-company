use super::{Profile, Reading, rules::CliVerdict};
use ac_agents::account::{Binding, label};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Lane {
    profile: String,
    provider: String,
    pub(super) readable: bool,
    pub(super) listed: bool,
}

pub(super) fn profiled(agent: &str) -> bool {
    ac_agents::worker::worker(agent).is_some_and(|w| w.profile_arg.is_some() || w.name == "pi")
}

impl Lane {
    pub(super) fn read(binding: &Binding, listed: bool) -> Option<Self> {
        binding.route().map(|r| Self {
            profile: r.profile.clone(),
            provider: r.provider.clone(),
            readable: r.readable,
            listed,
        })
    }

    pub(super) fn plain(&self) -> bool {
        label(&self.profile) && label(&self.provider)
    }
}

pub(super) fn availability(
    agent: &str,
    read: Option<&Reading>,
    models: &[String],
    skipped: bool,
    current: bool,
    at: u64,
) -> &'static str {
    let Some(r) = read else { return "No reading" };
    if r.service_missing(current, at) {
        return "CLI not found by the service";
    }
    if r.fit(agent, models, skipped, current, at) {
        return "Fit";
    }
    if !current {
        return "Stale or clock mismatch";
    }
    if skipped {
        return "Skipped";
    }
    match r.profile {
        Profile::Recognized => (),
        Profile::LoginRequired => return "Login required",
        Profile::Missing => return "CLI not found",
        Profile::Unverified => return "Login unverified",
        Profile::GoLogin => return "Go login",
        Profile::Unresolved => return "Profile not found",
        Profile::Auth => return "Profile auth unsupported",
        Profile::Own => return "Default sign-in overridden",
        Profile::Keyless => return "Provider key not set",
        Profile::Unchosen => return "Profile not chosen",
    }
    if !r.routable(agent, models) {
        return "No free-first model pair";
    }
    if r.lane(agent).is_some_and(|l| !l.readable && !l.listed) {
        return "Profile not allowed";
    }
    let allowance = r.admit(agent, models, skipped, at).map_err(|e| e.verdict);
    match (r.configured, r.observer, allowance) {
        (None, _, _) => "Unreadable configuration",
        (Some(false), _, _) => "Disabled, account mismatch or invalid model",
        (_, None, _) => "Observer unknown",
        (_, Some(false), _) => "Observer unavailable",
        (_, _, Err(CliVerdict::Exhausted)) => "Quota exhausted",
        (_, _, Err(_)) if r.quota.is_some() => "Quota expired",
        (_, _, Err(_)) => "Quota unknown",
        _ => "Unavailable",
    }
}
