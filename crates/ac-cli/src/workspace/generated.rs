// Generated from journal/spec/Workspace.lean.
pub const RULES: &str = "Workspace authority is checked inside the journal transaction.\n\n| Operation | Required authority facts |\n|---|---|\n| register | controller |\n| open | commander |\n| comment | participant |\n| assign | commander |\n| take | session, assigned |\n| report | session, assigned |\n| wait | session, assigned |\n| assess | commander |\n| revise | commander |\n| cancel | commander |\n| acknowledge | session, assigned |\n| propose | participant, current, accepted, previous |\n| publish | commander, current, accepted, proposal, previous |\n\nThe controller registers sessions. The authenticated browser is commander. A worker identifies its registered session through the trusted local CLI. Participant means commander or the currently assigned session. Existing journal revision, generation, owner and consumer checks also apply.\n";

#[derive(Clone, Copy)]
pub enum Action {
    Register,
    Open,
    Comment,
    Assign,
    Take,
    Report,
    Wait,
    Assess,
    Revise,
    Cancel,
    Acknowledge,
    Propose,
    Publish,
}

#[derive(Default)]
pub struct Facts {
    pub controller: bool,
    pub commander: bool,
    pub session: bool,
    pub assigned: bool,
    pub participant: bool,
    pub current: bool,
    pub accepted: bool,
    pub proposal: bool,
    pub previous: bool,
}

#[rustfmt::skip]
pub fn allowed(action: Action, facts: Facts) -> bool {
    (facts.controller || facts.commander || facts.session) && match action {
        Action::Register => facts.controller,
        Action::Open => facts.commander,
        Action::Comment => facts.participant,
        Action::Assign => facts.commander,
        Action::Take => facts.session && facts.assigned,
        Action::Report => facts.session && facts.assigned,
        Action::Wait => facts.session && facts.assigned,
        Action::Assess => facts.commander,
        Action::Revise => facts.commander,
        Action::Cancel => facts.commander,
        Action::Acknowledge => facts.session && facts.assigned,
        Action::Propose => facts.participant && facts.current && facts.accepted && facts.previous,
        Action::Publish => facts.commander && facts.current && facts.accepted && facts.proposal && facts.previous,
    }
}

#[derive(Debug, serde::Deserialize, serde::Serialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Register {
        session: String,
        engine: super::types::Engine,
        provider_session: String,
        label: String,
    },
    Open {
        title: String,
        body: String,
        requirements: String,
        session: String,
    },
    Comment {
        task: String,
        body: String,
    },
    Assign {
        task: String,
        expected: crate::journal::Expected,
        session: String,
        reason: String,
    },
    Take {
        task: String,
        expected: crate::journal::Expected,
    },
    Report {
        task: String,
        expected: crate::journal::Expected,
        sortie: String,
        summary: String,
        evidence: Vec<crate::journal::Evidence>,
    },
    Wait {
        task: String,
        expected: crate::journal::Expected,
        sortie: String,
        reason: String,
        resume_when: String,
        uncertain: bool,
    },
    Assess {
        task: String,
        expected: crate::journal::Expected,
        report: String,
        verdict: crate::journal::Verdict,
        summary: String,
        evidence: Vec<crate::journal::Evidence>,
    },
    Revise {
        task: String,
        expected: crate::journal::Expected,
        title: String,
        requirements: String,
        reason: String,
    },
    Cancel {
        task: String,
        expected: crate::journal::Expected,
        reason: String,
    },
    Acknowledge {
        task: String,
        comment: String,
    },
    Propose {
        task: String,
        expected: crate::journal::Expected,
        report: String,
        previous: Option<String>,
        title: String,
        markdown: String,
    },
    Publish {
        task: String,
        expected: crate::journal::Expected,
        proposal: String,
    },
}

impl Command {
    pub fn action(&self) -> Action {
        match self {
            Self::Register { .. } => Action::Register,
            Self::Open { .. } => Action::Open,
            Self::Comment { .. } => Action::Comment,
            Self::Assign { .. } => Action::Assign,
            Self::Take { .. } => Action::Take,
            Self::Report { .. } => Action::Report,
            Self::Wait { .. } => Action::Wait,
            Self::Assess { .. } => Action::Assess,
            Self::Revise { .. } => Action::Revise,
            Self::Cancel { .. } => Action::Cancel,
            Self::Acknowledge { .. } => Action::Acknowledge,
            Self::Propose { .. } => Action::Propose,
            Self::Publish { .. } => Action::Publish,
        }
    }
    pub fn task(&self) -> Option<&str> {
        match self {
            Self::Register { .. } => None,
            Self::Open { .. } => None,
            Self::Comment { task, .. } => Some(task),
            Self::Assign { task, .. } => Some(task),
            Self::Take { task, .. } => Some(task),
            Self::Report { task, .. } => Some(task),
            Self::Wait { task, .. } => Some(task),
            Self::Assess { task, .. } => Some(task),
            Self::Revise { task, .. } => Some(task),
            Self::Cancel { task, .. } => Some(task),
            Self::Acknowledge { task, .. } => Some(task),
            Self::Propose { task, .. } => Some(task),
            Self::Publish { task, .. } => Some(task),
        }
    }
}
