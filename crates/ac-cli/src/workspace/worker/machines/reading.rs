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
                self.credits.as_ref().and_then(|c| c.has_balance(time))
            } else {
                self.quota
                    .as_ref()
                    .and_then(|q| q.fresh(time).then_some(q.positive))
            };
            super::super::admission::allowance_of(quota)
        };
        rules::admit_cli(switch, &[allowance]).verdict == rules::CliVerdict::Allow
            && self.configured == Some(true)
            && self.routable(agent)
            && current
            && !self.service_missing(current, time)
            && self.observer == Some(true)
            && self.profile == Profile::Recognized
    }

    fn model_allowance(&self, agent: &str, model: &str, time: u64) -> rules::Allowance {
        if super::super::admission::uses_credits(agent) {
            return super::super::admission::allowance_of(
                self.credits
                    .as_ref()
                    .and_then(|c| c.allows_model(model, time)),
            );
        }
        let Some(quota) = self.quota.as_ref().filter(|q| q.fresh(time)) else {
            return rules::Allowance::Unreadable;
        };
        if !quota.positive {
            return rules::Allowance::Exhausted;
        }
        if agent == "claude"
            && let Some(keys) = self.model_windows.as_ref().and_then(|v| v.as_object())
            && let Some(key) = keys
                .keys()
                .find(|key| model == key.as_str() || model.contains(key.as_str()))
        {
            return match super::super::rotation::windows_positive(&keys[key], time) {
                Some(true) => rules::Allowance::Left,
                Some(false) => rules::Allowance::Exhausted,
                None => rules::Allowance::Unreadable,
            };
        }
        if agent == "agy" {
            let Some(group) = super::super::admission::model_group(agent, model) else {
                return rules::Allowance::Unreadable;
            };
            if let Some(windows) = self.groups.as_ref().and_then(|v| v.get(group)) {
                return match super::super::rotation::windows_positive(windows, time) {
                    Some(true) => rules::Allowance::Left,
                    Some(false) => rules::Allowance::Exhausted,
                    None => rules::Allowance::Unreadable,
                };
            }
            return if group == "Gemini Models" {
                rules::Allowance::Left
            } else {
                rules::Allowance::Unreadable
            };
        }
        rules::Allowance::Left
    }

    pub(super) fn models_state(
        &self,
        agent: &str,
        models: &[String],
        time: u64,
    ) -> (Option<String>, Option<String>) {
        if models.is_empty() {
            if agent == "pi" {
                return (None, Some("Pi needs a model in Settings".to_owned()));
            }
            return (None, Some("CLI default".to_owned()));
        }
        if let Some(unclear) = models
            .iter()
            .find(|m| agent == "agy" && super::super::admission::model_group(agent, m).is_none())
        {
            return (None, Some(format!("No allowance group for {unclear}")));
        }
        let allowances: Vec<_> = models
            .iter()
            .map(|model| self.model_allowance(agent, model, time))
            .collect();
        let admission = rules::admit_cli(rules::Switch::On, &allowances);
        if admission.verdict == rules::CliVerdict::Allow {
            return (models.get(admission.index as usize).cloned(), None);
        }
        (
            None,
            Some(super::super::admission::verdict_reason(
                admission.verdict,
                Some(agent),
            )),
        )
    }

    pub(super) fn lane(&self, agent: &str) -> Option<&Lane> {
        self.route.as_ref().filter(|l| profiled(agent) && l.plain())
    }

    pub(super) fn service_missing(&self, current: bool, at: u64) -> bool {
        rules::service_missing(current, self.missing_cli_at, at)
    }
}
