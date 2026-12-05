// Generated from journal/spec/Workspace.lean.
pub const RULES: &str = "Workspace mutations require an authenticated actor and check delegated authority inside the committing transaction.\n\n| Operation | Required facts |\n|---|---|\n| register | commander |\n| grant | commander |\n| revoke | commander |\n| open | create |\n| discuss | create |\n| context | manage |\n| comment | participant |\n| assign | manage |\n| take | session, work, routed |\n| report | session, work, routed |\n| wait | session, work, routed |\n| assess | assess |\n| revise | manage |\n| cancel | manage |\n| acknowledge | participant |\n| propose | participant, basis, covered, previous |\n| review | participant, proposal |\n| dispose | publish, proposal |\n| publish | publish, basis, covered, proposal, previous, reviewed |\n\nOnly the commander changes grants. Registered participants can contribute without adopting decisions. Capability, scope and revocation are distinct from identity and routing. Existing journal consumer, revision, generation and owner checks still apply. Publication repeats coverage, authority and review checks during recovery. External review provenance is recorded, not cryptographically attested.\n";

#[derive(Clone, Copy)]
pub enum Action {
    Register,
    Grant,
    Revoke,
    Open,
    Discuss,
    Context,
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
    Review,
    Dispose,
    Publish,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    Create,
    Work,
    Manage,
    Assess,
    Publish,
}

#[derive(Default)]
pub struct Facts {
    pub authenticated: bool,
    pub commander: bool,
    pub session: bool,
    pub participant: bool,
    pub create: bool,
    pub work: bool,
    pub manage: bool,
    pub assess: bool,
    pub publish: bool,
    pub routed: bool,
    pub basis: bool,
    pub covered: bool,
    pub previous: bool,
    pub proposal: bool,
    pub reviewed: bool,
}

#[rustfmt::skip]
pub fn allowed(action: Action, facts: Facts) -> bool {
    facts.authenticated && match action {
        Action::Register => facts.commander,
        Action::Grant => facts.commander,
        Action::Revoke => facts.commander,
        Action::Open => facts.create,
        Action::Discuss => facts.create,
        Action::Context => facts.manage,
        Action::Comment => facts.participant,
        Action::Assign => facts.manage,
        Action::Take => facts.session && facts.work && facts.routed,
        Action::Report => facts.session && facts.work && facts.routed,
        Action::Wait => facts.session && facts.work && facts.routed,
        Action::Assess => facts.assess,
        Action::Revise => facts.manage,
        Action::Cancel => facts.manage,
        Action::Acknowledge => facts.participant,
        Action::Propose => facts.participant && facts.basis && facts.covered && facts.previous,
        Action::Review => facts.participant && facts.proposal,
        Action::Dispose => facts.publish && facts.proposal,
        Action::Publish => facts.publish && facts.basis && facts.covered && facts.proposal && facts.previous && facts.reviewed,
    }
}

#[rustfmt::skip]
pub fn granted(actor: bool, scope: bool, capability: bool, revoked: bool) -> bool {
    match (actor, scope, capability, revoked) {
        (false, false, false, false) => false,
        (false, false, false, true) => false,
        (false, false, true, false) => false,
        (false, false, true, true) => false,
        (false, true, false, false) => false,
        (false, true, false, true) => false,
        (false, true, true, false) => false,
        (false, true, true, true) => false,
        (true, false, false, false) => false,
        (true, false, false, true) => false,
        (true, false, true, false) => false,
        (true, false, true, true) => false,
        (true, true, false, false) => false,
        (true, true, false, true) => false,
        (true, true, true, false) => true,
        (true, true, true, true) => false,
    }
}

#[rustfmt::skip]
pub fn review_eligible(subject: bool, independent: bool, complete: bool, available: bool, disposed: bool, blockers: bool) -> bool {
    match (subject, independent, complete, available, disposed, blockers) {
        (false, false, false, false, false, false) => false,
        (false, false, false, false, false, true) => false,
        (false, false, false, false, true, false) => false,
        (false, false, false, false, true, true) => false,
        (false, false, false, true, false, false) => false,
        (false, false, false, true, false, true) => false,
        (false, false, false, true, true, false) => false,
        (false, false, false, true, true, true) => false,
        (false, false, true, false, false, false) => false,
        (false, false, true, false, false, true) => false,
        (false, false, true, false, true, false) => false,
        (false, false, true, false, true, true) => false,
        (false, false, true, true, false, false) => false,
        (false, false, true, true, false, true) => false,
        (false, false, true, true, true, false) => false,
        (false, false, true, true, true, true) => false,
        (false, true, false, false, false, false) => false,
        (false, true, false, false, false, true) => false,
        (false, true, false, false, true, false) => false,
        (false, true, false, false, true, true) => false,
        (false, true, false, true, false, false) => false,
        (false, true, false, true, false, true) => false,
        (false, true, false, true, true, false) => false,
        (false, true, false, true, true, true) => false,
        (false, true, true, false, false, false) => false,
        (false, true, true, false, false, true) => false,
        (false, true, true, false, true, false) => false,
        (false, true, true, false, true, true) => false,
        (false, true, true, true, false, false) => false,
        (false, true, true, true, false, true) => false,
        (false, true, true, true, true, false) => false,
        (false, true, true, true, true, true) => false,
        (true, false, false, false, false, false) => false,
        (true, false, false, false, false, true) => false,
        (true, false, false, false, true, false) => false,
        (true, false, false, false, true, true) => false,
        (true, false, false, true, false, false) => false,
        (true, false, false, true, false, true) => false,
        (true, false, false, true, true, false) => false,
        (true, false, false, true, true, true) => false,
        (true, false, true, false, false, false) => false,
        (true, false, true, false, false, true) => false,
        (true, false, true, false, true, false) => false,
        (true, false, true, false, true, true) => false,
        (true, false, true, true, false, false) => false,
        (true, false, true, true, false, true) => false,
        (true, false, true, true, true, false) => false,
        (true, false, true, true, true, true) => false,
        (true, true, false, false, false, false) => false,
        (true, true, false, false, false, true) => false,
        (true, true, false, false, true, false) => false,
        (true, true, false, false, true, true) => false,
        (true, true, false, true, false, false) => false,
        (true, true, false, true, false, true) => false,
        (true, true, false, true, true, false) => false,
        (true, true, false, true, true, true) => false,
        (true, true, true, false, false, false) => false,
        (true, true, true, false, false, true) => false,
        (true, true, true, false, true, false) => false,
        (true, true, true, false, true, true) => false,
        (true, true, true, true, false, false) => false,
        (true, true, true, true, false, true) => false,
        (true, true, true, true, true, false) => true,
        (true, true, true, true, true, true) => false,
    }
}

pub fn review_ready(required: usize, eligible: usize, blockers: bool) -> bool {
    required <= 2 && eligible >= required && !blockers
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
    Grant {
        session: String,
        scope: super::types::Scope,
        capabilities: Vec<Capability>,
        source: crate::journal::Source,
        reason: String,
    },
    Revoke {
        grant: String,
        reason: String,
    },
    Open {
        title: String,
        body: String,
        requirements: String,
        session: Option<String>,
        consumer: String,
    },
    Discuss {
        target: super::types::Target,
        body: String,
        session: Option<String>,
    },
    Context {
        thread: String,
        revision: u64,
        target: super::types::Target,
        reason: String,
    },
    Comment {
        thread: String,
        body: String,
    },
    Assign {
        thread: String,
        generation: u64,
        expected: Option<crate::journal::Expected>,
        session: Option<String>,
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
        consumer: String,
        reason: String,
    },
    Cancel {
        task: String,
        expected: crate::journal::Expected,
        reason: String,
    },
    Acknowledge {
        thread: String,
        comment: String,
    },
    Propose {
        thread: String,
        basis: super::wiki::Basis,
        title: String,
        markdown: String,
        critique: super::wiki::Critique,
    },
    Review {
        thread: String,
        proposal: String,
        review: super::wiki::Review,
    },
    Dispose {
        thread: String,
        review: String,
        dispositions: Vec<super::wiki::Disposition>,
    },
    Publish {
        thread: String,
        proposal: String,
        digest: String,
    },
}

impl Command {
    pub fn action(&self) -> Action {
        match self {
            Self::Register { .. } => Action::Register,
            Self::Grant { .. } => Action::Grant,
            Self::Revoke { .. } => Action::Revoke,
            Self::Open { .. } => Action::Open,
            Self::Discuss { .. } => Action::Discuss,
            Self::Context { .. } => Action::Context,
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
            Self::Review { .. } => Action::Review,
            Self::Dispose { .. } => Action::Dispose,
            Self::Publish { .. } => Action::Publish,
        }
    }
    pub fn thread(&self) -> Option<&str> {
        match self {
            Self::Register { .. } => None,
            Self::Grant { .. } => None,
            Self::Revoke { .. } => None,
            Self::Open { .. } => None,
            Self::Discuss { .. } => None,
            Self::Context { thread, .. } => Some(thread),
            Self::Comment { thread, .. } => Some(thread),
            Self::Assign { thread, .. } => Some(thread),
            Self::Take { task, .. } => Some(task),
            Self::Report { task, .. } => Some(task),
            Self::Wait { task, .. } => Some(task),
            Self::Assess { task, .. } => Some(task),
            Self::Revise { task, .. } => Some(task),
            Self::Cancel { task, .. } => Some(task),
            Self::Acknowledge { thread, .. } => Some(thread),
            Self::Propose { thread, .. } => Some(thread),
            Self::Review { thread, .. } => Some(thread),
            Self::Dispose { thread, .. } => Some(thread),
            Self::Publish { thread, .. } => Some(thread),
        }
    }
}
