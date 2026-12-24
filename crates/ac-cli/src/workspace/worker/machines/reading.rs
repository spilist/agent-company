use super::super::{
    admission::{Admitted, CliRefusal, Evidence, admit, uses_credits},
    launch,
};
use super::{Lane, Profile, Reading, profiled, routed, rules};

impl Reading {
    pub(super) fn routable(&self, agent: &str, models: &[String]) -> bool {
        rules::route_ready(routed(agent), self.free) && launch::pair(agent, models).is_ok()
    }

    pub(super) fn admit(
        &self,
        agent: &str,
        models: &[String],
        skipped: bool,
        time: u64,
    ) -> Result<Admitted, CliRefusal> {
        let switch = if skipped {
            rules::Switch::Skipped
        } else {
            rules::Switch::On
        };
        let evidence = Evidence {
            uncounted: (routed(agent) && self.free)
                || (!uses_credits(agent)
                    && self.lane(agent).is_some_and(|l| !l.readable && l.listed)),
            quota: self.quota.as_ref(),
            other: self.other_quota.as_ref(),
            credits: self.credits.as_ref(),
        };
        let allowances = evidence.allowances(agent, models, time);
        admit(agent, switch, models, &allowances)
    }

    pub(super) fn fit(
        &self,
        agent: &str,
        models: &[String],
        skipped: bool,
        current: bool,
        time: u64,
    ) -> bool {
        self.admit(agent, models, skipped, time).is_ok()
            && self.configured == Some(true)
            && self.routable(agent, models)
            && current
            && !self.service_missing(current, time)
            && self.observer == Some(true)
            && self.profile == Profile::Recognized
    }

    pub(super) fn lane(&self, agent: &str) -> Option<&Lane> {
        self.route.as_ref().filter(|l| profiled(agent) && l.plain())
    }

    pub(super) fn service_missing(&self, current: bool, at: u64) -> bool {
        rules::service_missing(current, self.missing_cli_at, at)
    }
}
