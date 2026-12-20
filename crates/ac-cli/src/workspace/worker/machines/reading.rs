use super::{Lane, Profile, QuotaBasis, Reading, profiled, routed, rules};

impl Reading {
    fn positive(&self, time: u64) -> bool {
        self.quota
            .as_ref()
            .is_some_and(|q| q.positive && q.fresh(time))
    }

    fn free_route(&self, agent: &str) -> bool {
        routed(agent) && self.free && !self.free_exhausted
    }

    pub(super) fn routable(&self, agent: &str, time: u64) -> bool {
        rules::route_ready(routed(agent), self.free)
            && (!routed(agent) || !self.free_exhausted || self.positive(time))
    }

    fn usage_admits(&self, agent: &str, positive: bool) -> bool {
        let lane = self.lane(agent);
        rules::usage_admits(
            self.free_route(agent),
            lane.is_some_and(|l| !l.readable),
            lane.is_some_and(|l| l.listed),
            positive,
        )
    }

    pub(super) fn quota_basis(&self, agent: &str) -> Option<QuotaBasis> {
        let quota = self.quota.as_ref()?;
        (!self.usage_admits(agent, false)).then_some(QuotaBasis {
            updated_at: quota.updated_at,
            reset_at: quota.reset_at,
        })
    }

    pub(super) fn fit(&self, agent: &str, skipped: bool, current: bool, time: u64) -> bool {
        rules::eligible(
            rules::enabled_for_rotation(
                self.configured == Some(true) && rules::route_ready(routed(agent), self.free),
                skipped,
            ),
            self.usage_admits(agent, self.positive(time)),
            current
                && !self.service_missing(current, time)
                && self.observer == Some(true)
                && self.profile == Profile::Recognized,
        )
    }

    pub(super) fn lane(&self, agent: &str) -> Option<&Lane> {
        self.route.as_ref().filter(|l| profiled(agent) && l.plain())
    }

    pub(super) fn service_missing(&self, current: bool, at: u64) -> bool {
        rules::service_missing(current, self.missing_cli_at, at)
    }
}
