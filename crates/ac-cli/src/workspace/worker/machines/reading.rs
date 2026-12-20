use super::{Lane, Profile, Reading, profiled, routed, rules};
use std::{collections::BTreeMap, path::Path};

pub(super) fn skip_off_unless_true(off: &Option<bool>) -> bool {
    *off != Some(true)
}

pub(super) fn imported_peers(root: &Path) -> BTreeMap<String, super::Survey> {
    let Some(serde_json::Value::Object(map)) = super::load::<serde_json::Value>(root, super::PEERS)
    else {
        return BTreeMap::new();
    };
    map.into_iter()
        .filter_map(|(name, value)| {
            serde_json::from_value(value)
                .ok()
                .map(|survey| (name, survey))
        })
        .collect()
}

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

    pub(super) fn fit(&self, agent: &str, skipped: bool, current: bool, time: u64) -> bool {
        rules::eligible(
            rules::enabled_for_rotation(
                self.configured == Some(true)
                    && self.off != Some(true)
                    && rules::route_ready(routed(agent), self.free),
                skipped,
            ),
            rules::usage_admits(
                self.free_route(agent),
                self.lane(agent).is_some_and(|l| !l.readable),
                self.lane(agent).is_some_and(|l| l.listed),
                self.positive(time),
            ),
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
