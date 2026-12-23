use super::generated::{Phase, State};
use crate::conversations::Event;
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub key: String,
    pub actor: String,
    pub command: Command,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Mission {
        title: String,
        intent: String,
        source: Source,
        /// The repository the goal belongs to; none leaves it to the home repository.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        repository: Option<String>,
    },
    ConcludeGoal {
        mission: String,
        mission_revision: u64,
        work_key: String,
        outcome: GoalOutcome,
        reason: String,
        evidence: Vec<Evidence>,
    },
    ReviseMission {
        mission: String,
        expected_revision: u64,
        title: String,
        intent: String,
        source: Source,
    },
    Task {
        mission: String,
        mission_revision: u64,
        title: String,
        requirements: String,
        consumer: String,
        authority: String,
        reference: Option<String>,
        /// The repository the task names, when it is not its goal's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        repository: Option<String>,
    },
    Revise {
        task: String,
        expected: Expected,
        title: String,
        requirements: String,
        consumer: String,
        authority: String,
        reason: String,
    },
    Claim {
        task: String,
        expected: Expected,
    },
    Report {
        task: String,
        expected: Expected,
        sortie: String,
        summary: String,
        evidence: Vec<Evidence>,
        commit: Option<String>,
    },
    Wait {
        task: String,
        expected: Expected,
        sortie: String,
        reason: String,
        resume_when: String,
        uncertain: bool,
        commit: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<Vec<String>>,
    },
    Assess {
        task: String,
        expected: Expected,
        report: String,
        verdict: Verdict,
        summary: String,
        evidence: Vec<Evidence>,
    },
    Cancel {
        task: String,
        expected: Expected,
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub session: String,
    pub event: String,
    pub snapshot: String,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Expected {
    pub mission_revision: u64,
    pub revision: u64,
    pub generation: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub reference: String,
    pub observation: String,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Accept,
    Reject,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GoalOutcome {
    Achieved,
    Stopped,
    Legacy,
}

impl GoalOutcome {
    pub fn name(self) -> &'static str {
        match self {
            Self::Achieved => "achieved",
            Self::Stopped => "stopped",
            Self::Legacy => "legacy",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "achieved" => Some(Self::Achieved),
            "stopped" => Some(Self::Stopped),
            "legacy" => Some(Self::Legacy),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct MissionOutcome {
    pub seq: i64,
    pub key: String,
    pub mission: String,
    pub outcome: GoalOutcome,
    pub reason: String,
    pub evidence: Vec<Evidence>,
    pub actor: String,
    pub recorded_at: String,
    pub work_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub superseded_at: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Mission {
    pub id: String,
    pub revisions: Vec<MissionRevision>,
    /// Fixed when the goal is made; a goal made before repositories existed names none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct MissionRevision {
    pub revision: u64,
    pub title: String,
    pub intent: String,
    pub source: Source,
    pub original: Event,
    pub before: Vec<Event>,
    pub after: Vec<Event>,
    pub actor: String,
    pub recorded_at: String,
    /// The later text of the cited workspace message, when its author amended it after the text
    /// this revision cites. A view fills it; it is never stored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amended: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Task {
    pub id: String,
    pub mission: String,
    pub state: State,
    pub current_sortie: Option<String>,
    pub latest_report: Option<String>,
    pub reference: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    /// The saved commit the next worker starts from, from the return to ready until a report.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continues: Option<String>,
    pub revisions: Vec<TaskRevision>,
    pub sorties: Vec<Sortie>,
    pub reports: Vec<Report>,
    pub assessments: Vec<Assessment>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TaskRevision {
    pub revision: u64,
    pub mission_revision: u64,
    pub title: String,
    pub requirements: String,
    pub consumer: String,
    pub authority: String,
    pub reason: String,
    pub actor: String,
    pub recorded_at: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Sortie {
    pub id: String,
    pub owner: String,
    pub basis: Expected,
    pub recorded_at: String,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GateStatus {
    Pass,
    Fail,
    NotRun,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Gate {
    pub status: GateStatus,
    pub observation: String,
}

/// The shape every malformed gate is refused with, in one message.
pub const GATE_SHAPE: &str = "{\"status\": \"pass\", \"observation\": \"cargo xtask verify passed\"}, {\"status\": \"fail\", \"observation\": \"cargo xtask verify failed at docs check\"}, or {\"status\": \"not_run\", \"observation\": \"cargo xtask verify not_run because build tools are absent\"}. Omit gate to record not_run.";

impl<'de> Deserialize<'de> for Gate {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        // Object shape only: a struct-from-sequence decode would accept
        // ["pass", "x"], which callers never sent.
        let value = serde_json::Value::deserialize(deserializer).map_err(|error| {
            serde::de::Error::custom(format!("gate needs {GATE_SHAPE} Got {error}."))
        })?;
        let (status, observation) = match &value {
            serde_json::Value::Object(map) => {
                let status = map.get("status").and_then(|v| v.as_str());
                let observation = map.get("observation").and_then(|v| v.as_str());
                match (status, observation) {
                    (Some(status), Some(observation)) => (status, observation),
                    _ => {
                        return Err(serde::de::Error::custom(format!(
                            "gate needs {GATE_SHAPE} Got {value}."
                        )));
                    }
                }
            }
            _ => {
                return Err(serde::de::Error::custom(format!(
                    "gate needs {GATE_SHAPE} Got {value}."
                )));
            }
        };
        let parsed: GateStatus =
            serde_json::from_value(serde_json::Value::String(status.to_owned())).map_err(
                |error| serde::de::Error::custom(format!("gate needs {GATE_SHAPE} Got {error}.")),
            )?;
        Ok(Gate {
            status: parsed,
            observation: observation.to_owned(),
        })
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Report {
    pub id: String,
    pub sortie: String,
    pub basis: Expected,
    pub actor: String,
    pub outcome: Outcome,
    pub summary: String,
    pub resume_when: Option<String>,
    pub evidence: Vec<Evidence>,
    #[serde(default)]
    pub commit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate: Option<Gate>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub after: Vec<Prerequisite>,
    pub recorded_at: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Prerequisite {
    pub task: String,
    pub revision: u64,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Delivered,
    Waiting,
    Uncertain,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Assessment {
    pub id: String,
    pub report: String,
    pub basis: Expected,
    pub consumer: String,
    pub verdict: Verdict,
    pub summary: String,
    pub evidence: Vec<Evidence>,
    pub recorded_at: String,
}

#[derive(Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Receipt {
    pub key: String,
    pub object: String,
    pub mission_revision: u64,
    pub state: Option<State>,
    pub recorded_at: String,
}

#[derive(Serialize)]
pub struct Journal {
    pub schema: &'static str,
    pub store: String,
    pub observed_at: String,
    pub missions: Vec<Mission>,
    pub tasks: Vec<Task>,
    pub outcomes: Vec<MissionOutcome>,
    pub entries: Vec<Entry>,
}

#[derive(Deserialize, Serialize)]
pub struct Entry {
    pub sequence: i64,
    pub request: Request,
    pub receipt: Receipt,
}

impl Task {
    pub fn assessment_for(&self, report: &Report) -> Option<&Assessment> {
        self.assessments.iter().rfind(|a| a.report == report.id)
    }

    /// The latest commit a wait or report names, unless that report was accepted.
    pub fn saved_commit(&self) -> Option<&str> {
        let saved = self.reports.iter().rfind(|r| r.commit.is_some())?;
        let accepted = |a: &Assessment| a.verdict == Verdict::Accept;
        (!self.assessment_for(saved).is_some_and(accepted)).then_some(saved.commit.as_deref()?)
    }

    pub fn requirements(&self) -> &TaskRevision {
        self.revisions.last().expect("task has an initial revision")
    }

    pub fn unchanged_since(&self, revision: u64) -> bool {
        let now = self.requirements();
        self.revisions.iter().any(|then| {
            then.revision == revision
                && then.requirements == now.requirements
                && then.consumer == now.consumer
        })
    }

    pub fn basis(&self, mission_revision: u64) -> Expected {
        Expected {
            mission_revision,
            revision: self.state.revision,
            generation: self.state.generation,
        }
    }

    pub fn new(
        id: String,
        mission: String,
        revision: TaskRevision,
        reference: Option<String>,
        repository: Option<String>,
    ) -> Self {
        Self {
            id,
            mission,
            state: State {
                phase: Phase::Ready,
                revision: 1,
                generation: 0,
            },
            current_sortie: None,
            latest_report: None,
            reference,
            repository,
            continues: None,
            revisions: vec![revision],
            sorties: vec![],
            reports: vec![],
            assessments: vec![],
        }
    }
}

impl Mission {
    pub fn current(&self) -> &MissionRevision {
        self.revisions
            .last()
            .expect("mission has an initial revision")
    }
}
