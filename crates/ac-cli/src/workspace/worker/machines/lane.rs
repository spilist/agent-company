use super::{Profile, Reading, routed, rules};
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
    skipped: bool,
    current: bool,
    at: u64,
    fit: bool,
) -> &'static str {
    if fit {
        return "Fit";
    }
    if skipped {
        return "Skipped";
    }
    let Some(r) = read else { return "No reading" };
    if !current {
        return "Stale or clock mismatch";
    }
    if r.off == Some(true) {
        return "Off";
    }
    if r.configured.is_none() {
        return "Unreadable configuration";
    }
    if r.service_missing(current, at) {
        return "CLI not found by the service";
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
    if !rules::route_ready(routed(agent), r.free) {
        return "No free-first model pair";
    }
    if r.lane(agent).is_some_and(|l| !l.readable && !l.listed) {
        return "Profile not allowed";
    }
    match (r.configured, r.observer, &r.quota) {
        (None, _, _) => "Unreadable configuration",
        (Some(false), _, _) => "Disabled, account mismatch or invalid model",
        (_, None, _) => "Observer unknown",
        (_, Some(false), _) => "Observer unavailable",
        (_, _, None) => "Quota unknown",
        (_, _, Some(q)) if !q.fresh(at) => "Quota expired",
        (_, _, Some(q)) if !q.positive => "Quota exhausted",
        _ => "Unavailable",
    }
}
