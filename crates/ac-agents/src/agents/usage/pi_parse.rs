use super::{Record, label};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SubagentExpected {
    pub mode: String,
    pub agents: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct SubagentResult {
    pub mode: String,
    pub agents: Vec<Option<String>>,
    pub steps: Vec<Option<u64>>,
    pub terminal_failure: bool,
}

impl SubagentResult {
    pub fn completes(&self, expected: &SubagentExpected) -> bool {
        let count = self.agents.len();
        if self.mode != expected.mode
            || count == 0
            || count > expected.agents.len()
            || self
                .agents
                .iter()
                .zip(&expected.agents)
                .any(|(actual, wanted)| actual.as_deref() != Some(wanted))
        {
            return false;
        }
        let ordered_steps = self
            .steps
            .iter()
            .enumerate()
            .all(|(index, step)| *step == Some(u64::try_from(index + 1).unwrap_or(u64::MAX)));
        if expected.mode == "chain" && !ordered_steps {
            return false;
        }
        match expected.mode.as_str() {
            "single" | "parallel" => count == expected.agents.len(),
            "chain" => count == expected.agents.len() || self.terminal_failure,
            _ => false,
        }
    }
}

pub(super) fn subagent_expected(part: &Value) -> Option<SubagentExpected> {
    let arguments = match &part["arguments"] {
        Value::Object(_) => &part["arguments"],
        Value::String(text) => {
            let parsed: Value = serde_json::from_str(text).ok()?;
            return subagent_arguments(&parsed);
        }
        _ => return None,
    };
    subagent_arguments(arguments)
}

fn subagent_arguments(arguments: &Value) -> Option<SubagentExpected> {
    for (field, mode) in [("tasks", "parallel"), ("chain", "chain")] {
        if let Some(items) = arguments[field]
            .as_array()
            .filter(|items| !items.is_empty())
        {
            let agents = items
                .iter()
                .map(|item| {
                    item["agent"]
                        .as_str()
                        .filter(|name| !name.is_empty())
                        .map(str::to_owned)
                })
                .collect::<Option<Vec<_>>>()?;
            return Some(SubagentExpected {
                mode: mode.into(),
                agents,
            });
        }
    }
    let agent = arguments["agent"]
        .as_str()
        .filter(|name| !name.is_empty())?;
    arguments["task"].as_str()?;
    Some(SubagentExpected {
        mode: "single".into(),
        agents: vec![agent.into()],
    })
}

pub(super) fn pi_usage(v: &Value) -> Record {
    let key = v["id"].as_str().filter(|key| !key.is_empty());
    let provider = v["provider"].as_str().filter(|name| !name.is_empty());
    let model = v["model"].as_str().filter(|name| !name.is_empty());
    let usage = &v["usage"];
    let (Some(key), Some(provider), Some(model)) = (key, provider, model) else {
        return Record::Gap;
    };
    let counts = ["input", "cacheRead", "cacheWrite", "output"].map(|field| usage[field].as_u64());
    if counts.iter().any(Option::is_none) {
        return Record::Gap;
    }
    Record::Message {
        key: format!("auxiliary:{key}"),
        model: label(&Value::String(model.into())),
        provider: label(&Value::String(provider.into())),
        counts,
        gap: false,
        opens: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(steps: Vec<Option<u64>>, terminal_failure: bool) -> SubagentResult {
        SubagentResult {
            mode: "chain".into(),
            agents: vec![Some("planner".into()), Some("reviewer".into())],
            steps,
            terminal_failure,
        }
    }

    #[test]
    fn every_chain_requires_consecutive_one_based_steps() {
        let expected = SubagentExpected {
            mode: "chain".into(),
            agents: vec!["planner".into(), "reviewer".into()],
        };
        assert!(result(vec![Some(1), Some(2)], false).completes(&expected));
        for invalid in [
            vec![Some(1), Some(1)],
            vec![None, Some(2)],
            vec![Some(2), Some(1)],
            vec![Some(1), Some(3)],
        ] {
            assert!(
                !result(invalid.clone(), false).completes(&expected),
                "{invalid:?}"
            );
            assert!(!result(invalid, true).completes(&expected));
        }
    }

    #[test]
    fn a_terminally_failed_short_chain_still_requires_ordered_steps() {
        let expected = SubagentExpected {
            mode: "chain".into(),
            agents: vec!["planner".into(), "reviewer".into()],
        };
        let short = result(vec![Some(1)], true);
        assert!(short.completes(&expected));
        assert!(!result(vec![Some(2)], true).completes(&expected));
    }
}
