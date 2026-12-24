use super::{Lane, Profile, Reading, profiled, routed, rules};

impl Reading {
    pub(super) fn routable(&self, agent: &str) -> bool {
        rules::route_ready(routed(agent), self.free)
    }

    pub(super) fn fit(&self, agent: &str, skipped: bool, current: bool, time: u64) -> bool {
        let switch = if skipped {
            rules::Switch::Skipped
        } else {
            rules::Switch::On
        };
        let uncounted = (routed(agent) && self.free)
            || (agent != "pi" && self.lane(agent).is_some_and(|l| !l.readable && l.listed));
        let allowance = if uncounted {
            rules::Allowance::Uncounted
        } else {
            let quota = if agent == "pi" {
                self.credits
                    .as_ref()
                    .and_then(|c| c.has_balance(None, time))
            } else {
                self.quota
                    .as_ref()
                    .and_then(|q| q.fresh(time).then_some(q.positive))
            };
            super::super::admission::allowance_of(quota)
        };
        rules::admit_cli(switch, allowance) == rules::CliVerdict::Allow
            && self.configured == Some(true)
            && self.routable(agent)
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
