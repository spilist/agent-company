// Generated from threads/spec/Workspace.lean.
use super::generated::{Action, Capability};

#[derive(Debug, serde::Deserialize, serde::Serialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Register {
        session: String,
        engine: String,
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
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cancelled_peer: Option<String>,
        reason: String,
    },
    Open {
        title: String,
        body: String,
        requirements: String,
        session: Option<String>,
        consumer: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        repository: Option<String>,
    },
    Discuss {
        target: super::types::Target,
        body: String,
        follow_up: Option<String>,
        session: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        images: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        image_releases: Option<Vec<Option<String>>>,
    },
    Context {
        thread: String,
        revision: u64,
        target: super::types::Target,
        reason: String,
    },
    Comment {
        thread: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        opinion_only: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        landing_review: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        handover: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request_reply: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reply_digest: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        wake_key: Option<String>,
        body: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        images: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        image_releases: Option<Vec<Option<String>>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        in_reply_to: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outcome: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        report: Option<String>,
    },
    Assign {
        thread: String,
        generation: u64,
        expected: Option<crate::journal::Expected>,
        session: Option<String>,
        reason: String,
        resume_report: Option<String>,
        resume_trigger: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seat_ready: Option<bool>,
    },
    ReturnThread {
        thread: String,
        generation: u64,
        session: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        peer_recall: Option<bool>,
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
        commit: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gate: Option<crate::journal::Gate>,
    },
    Wait {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        worker_limit: Option<super::types::WorkerLimit>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        worker_idle: Option<super::types::WorkerIdle>,
        task: String,
        expected: crate::journal::Expected,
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
        digest: String,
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
    Commission {
        role: String,
        sessions: Vec<String>,
        scope: super::types::Scope,
        capabilities: Vec<Capability>,
        source: crate::journal::Source,
        reason: String,
    },
    RevokeCommission {
        commission: String,
        reason: String,
    },
    Bind {
        commission: String,
        generation: u64,
        session: String,
        reason: String,
        evidence: Vec<crate::journal::Evidence>,
    },
    Frame {
        thread: String,
        basis: super::wiki::Basis,
        title: String,
        summary: String,
        next: String,
        attention: super::types::Attention,
        links: Vec<super::types::Target>,
        evidence: Vec<crate::journal::Evidence>,
    },
    Question {
        thread: String,
        basis: super::wiki::Basis,
        body: String,
        options: Vec<String>,
        respondent: String,
        affects: Vec<super::types::Target>,
        supersedes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        about: Option<super::types::QuestionSubject>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        grounds: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        images: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        evidence_html: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tailscale: Option<super::types::question::Effect>,
    },
    Answer {
        thread: String,
        question: String,
        basis: super::wiki::Basis,
        body: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        images: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        image_releases: Option<Vec<Option<String>>>,
    },
    RecognizeAnswer {
        thread: String,
        question: String,
        basis: super::wiki::Basis,
        comment: String,
        digest: String,
        choice: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rationale: Option<String>,
        reviewed: Option<Vec<String>>,
    },
    WithdrawQuestion {
        thread: String,
        question: String,
        reason: String,
    },
    Interpret {
        thread: String,
        basis: super::wiki::Basis,
        mission: Option<String>,
        mission_revision: Option<u64>,
        title: String,
        intent: String,
        source: crate::journal::Source,
        reason: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        repository: Option<String>,
    },
    Work {
        thread: String,
        basis: super::wiki::Basis,
        mission: String,
        mission_revision: u64,
        title: String,
        requirements: String,
        consumer: String,
        session: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        repository: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        in_reply_to: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        wake_key: Option<String>,
    },
    Reconcile {
        thread: String,
        publication: String,
        reason: String,
    },
    Hold {
        thread: String,
        seconds: u64,
        reason: String,
    },
    Observe {
        valid_seconds: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unknown_seconds: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        settle_seconds: Option<u64>,
        readings: Vec<super::types::Reading>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        edit_reading: Option<super::types::ReadingEdit>,
    },
    Retract {
        subjects: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        report_sequence: Option<u64>,
    },
    EndReporter {
        reporter: String,
        report_sequence: u64,
        observed_at: String,
        reason: String,
    },
    Amend {
        thread: String,
        comment: String,
        body: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expected_digest: Option<String>,
    },
    Repository {
        slug: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        remote: Option<String>,
        reason: String,
    },
    PlaceGoal {
        mission: String,
        area: String,
        previous: Option<String>,
        reason: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mission_revision: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        display_title: Option<String>,
    },
    Promise {
        thread: String,
        body: String,
        source: String,
        deadline: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outcome_kind: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outcome_reference: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outcome_phase: Option<String>,
    },
    ResolvePromise {
        thread: String,
        promise: String,
        evidence: Option<String>,
        reason: Option<String>,
    },
    RebindPromise {
        thread: String,
        promise: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outcome_kind: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outcome_reference: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outcome_phase: Option<String>,
    },
    MessageOutcome {
        thread: String,
        source: String,
        kind: String,
        reference: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    ResolveReply {
        thread: String,
        source: String,
        digest: String,
        reason: String,
    },
    Wip {
        limit: u64,
        reason: String,
    },
    Retro {
        hour: u64,
        minute: u64,
        period_hours: u64,
        reason: String,
    },
    SeatLoop {
        enabled: bool,
        skip: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        models: Option<std::collections::BTreeMap<String, Vec<String>>>,
        reason: String,
        expected: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stand_in_wakes: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stand_in_quiet_minutes: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stand_in_unlock: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stand_in_lock: Option<String>,
    },
    Wake {
        thread: String,
        comment: String,
        digest: String,
    },
    ConcludeGoal {
        mission: String,
        mission_revision: u64,
        work_key: String,
        outcome: crate::journal::GoalOutcome,
        reason: String,
        evidence: Vec<crate::journal::Evidence>,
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
            Self::ReturnThread { .. } => Action::ReturnThread,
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
            Self::Commission { .. } => Action::Commission,
            Self::RevokeCommission { .. } => Action::RevokeCommission,
            Self::Bind { .. } => Action::Bind,
            Self::Frame { .. } => Action::Frame,
            Self::Question { .. } => Action::Question,
            Self::Answer { .. } => Action::Answer,
            Self::RecognizeAnswer { .. } => Action::RecognizeAnswer,
            Self::WithdrawQuestion { .. } => Action::WithdrawQuestion,
            Self::Interpret { .. } => Action::Interpret,
            Self::Work { .. } => Action::Work,
            Self::Reconcile { .. } => Action::Reconcile,
            Self::Hold { .. } => Action::Hold,
            Self::Observe { .. } => Action::Observe,
            Self::Retract { .. } => Action::Retract,
            Self::EndReporter { .. } => Action::EndReporter,
            Self::Amend { .. } => Action::Amend,
            Self::Repository { .. } => Action::Repository,
            Self::PlaceGoal { .. } => Action::PlaceGoal,
            Self::Promise { .. } => Action::Promise,
            Self::ResolvePromise { .. } => Action::ResolvePromise,
            Self::RebindPromise { .. } => Action::RebindPromise,
            Self::MessageOutcome { .. } => Action::MessageOutcome,
            Self::ResolveReply { .. } => Action::ResolveReply,
            Self::Wip { .. } => Action::Wip,
            Self::Retro { .. } => Action::Retro,
            Self::SeatLoop { .. } => Action::SeatLoop,
            Self::Wake { .. } => Action::Wake,
            Self::ConcludeGoal { .. } => Action::ConcludeGoal,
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
            Self::ReturnThread { thread, .. } => Some(thread),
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
            Self::Commission { .. } => None,
            Self::RevokeCommission { .. } => None,
            Self::Bind { .. } => None,
            Self::Frame { thread, .. } => Some(thread),
            Self::Question { thread, .. } => Some(thread),
            Self::Answer { thread, .. } => Some(thread),
            Self::RecognizeAnswer { thread, .. } => Some(thread),
            Self::WithdrawQuestion { thread, .. } => Some(thread),
            Self::Interpret { thread, .. } => Some(thread),
            Self::Work { thread, .. } => Some(thread),
            Self::Reconcile { thread, .. } => Some(thread),
            Self::Hold { thread, .. } => Some(thread),
            Self::Observe { .. } => None,
            Self::Retract { .. } => None,
            Self::EndReporter { .. } => None,
            Self::Amend { thread, .. } => Some(thread),
            Self::Repository { .. } => None,
            Self::PlaceGoal { .. } => None,
            Self::Promise { thread, .. } => Some(thread),
            Self::ResolvePromise { thread, .. } => Some(thread),
            Self::RebindPromise { thread, .. } => Some(thread),
            Self::MessageOutcome { thread, .. } => Some(thread),
            Self::ResolveReply { thread, .. } => Some(thread),
            Self::Wip { .. } => None,
            Self::Retro { .. } => None,
            Self::SeatLoop { .. } => None,
            Self::Wake { thread, .. } => Some(thread),
            Self::ConcludeGoal { .. } => None,
        }
    }
}
