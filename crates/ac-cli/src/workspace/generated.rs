// Generated from journal/spec/Workspace.lean.
pub const RULES: &str = "Workspace mutations require an authenticated actor and check delegated authority inside the committing transaction.\n\n| Operation | Required facts |\n|---|---|\n| register | administrator |\n| grant | administrator |\n| revoke | administrator |\n| open | create |\n| discuss | create |\n| context | manage |\n| comment | participant |\n| assign | manage |\n| return_thread | manage |\n| take | session, work, routed |\n| report | session, work, routed |\n| wait | session, work, routed |\n| assess | assess |\n| revise | manage |\n| cancel | manage |\n| acknowledge | participant |\n| propose | participant, basis, covered, previous |\n| review | participant, proposal |\n| dispose | participant, disposer, proposal |\n| publish | publish, basis, covered, proposal, previous, reviewed, decisions |\n| dismiss | manage |\n| commission | commander |\n| revoke_commission | commander |\n| bind | lifecycle, enrolled |\n| frame | manage, basis, covered, previous |\n| question | manage, basis, covered, previous |\n| answer | participant, respondent, proposal, basis, covered, previous |\n| recognize_answer | session, manage, basis, covered, previous, proposal |\n| withdraw_question | manage, proposal |\n| interpret | create, basis, covered, previous |\n| work | create, basis, covered, previous |\n| reconcile | manage, proposal |\n| attest_source | commander |\n| hold | manage |\n| observe | session |\n| retract | session |\n| end_reporter | session, manage |\n| amend | participant, author |\n| repository | manage |\n| place_goal | manage |\n| promise | participant, session |\n| resolve_promise | participant, session, author |\n| rebind_promise | participant, session, author |\n| message_outcome | participant, session |\n| resolve_reply | participant, session |\n| wip | commander |\n| partition | participant, session |\n| retro | commander |\n| seat_loop | commander |\n| release_target | commander |\n| release | commander |\n| release_claim | session |\n| release_observation | session |\n\nThe commander or the administration key registers sessions and changes grants, and that key passes nothing else; only the commander changes commissions. Binding requires the active expected generation and an enrolled successor; original commissions remain the authority. Registered participants can contribute without adopting decisions. A delivered review finding is settled by a holder of the publish grant or by the author of the proposal it was delivered on; the latest disposition of a finding stands and every earlier one stays recorded. A sent message is amended only by the identity that wrote it; the original stays recorded. Frames and interpretations require a current complete basis; answers also require the named respondent and unanswered question. Capability, scope and revocation are distinct from identity and routing. Existing journal consumer, revision, generation and owner checks still apply. Publication repeats coverage, original authority and review checks during recovery, including successor reconciliation. External review provenance is recorded, not cryptographically attested. A registered identity reports readings only under its own name; a reading grants no authority and starts no delivery, and past the validity its source declared it is shown as unknown.\nAn identity retracts its own named subjects, ending those occurrences and preserving all other readings. For retract, report_sequence guards against a newer report. Omission or null retracts unconditionally.\nA session that manages the whole workspace may end another reporter that stopped: naming the reporter, sequence and time of its last report removes its readings only while that sequence is current and all readings still carry that time, and a later report stands as any report.\n";

pub const COMMAND_DESCRIPTIONS: &str = "[{\"fields\":{\"engine\":\"String\",\"label\":\"String\",\"provider_session\":\"String\",\"session\":\"String\"},\"operation\":\"register\",\"required_facts\":[\"authenticated\",\"administrator\"]},{\"fields\":{\"capabilities\":\"Vec<Capability>\",\"reason\":\"String\",\"scope\":\"super::types::Scope\",\"session\":\"String\",\"source\":\"crate::journal::Source\"},\"operation\":\"grant\",\"required_facts\":[\"authenticated\",\"administrator\"]},{\"fields\":{\"cancelled_peer\":\"Option<String>\",\"grant\":\"String\",\"reason\":\"String\"},\"operation\":\"revoke\",\"required_facts\":[\"authenticated\",\"administrator\"]},{\"fields\":{\"body\":\"String\",\"consumer\":\"String\",\"repository\":\"Option<String>\",\"requirements\":\"String\",\"session\":\"Option<String>\",\"title\":\"String\"},\"operation\":\"open\",\"required_facts\":[\"authenticated\",\"create\"]},{\"fields\":{\"body\":\"String\",\"follow_up\":\"Option<String>\",\"image_releases\":\"Option<Vec<Option<String>>>\",\"images\":\"Option<Vec<String>>\",\"session\":\"Option<String>\",\"target\":\"super::types::Target\"},\"operation\":\"discuss\",\"required_facts\":[\"authenticated\",\"create\"]},{\"fields\":{\"reason\":\"String\",\"revision\":\"u64\",\"target\":\"super::types::Target\",\"thread\":\"String\"},\"operation\":\"context\",\"required_facts\":[\"authenticated\",\"manage\"]},{\"fields\":{\"body\":\"String\",\"image_releases\":\"Option<Vec<Option<String>>>\",\"images\":\"Option<Vec<String>>\",\"in_reply_to\":\"Option<String>\",\"landing_review\":\"Option<bool>\",\"opinion_only\":\"Option<bool>\",\"outcome\":\"Option<String>\",\"reason\":\"Option<String>\",\"reply_digest\":\"Option<String>\",\"report\":\"Option<String>\",\"request_reply\":\"Option<bool>\",\"thread\":\"String\"},\"operation\":\"comment\",\"required_facts\":[\"authenticated\",\"participant\"]},{\"fields\":{\"expected\":\"Option<crate::journal::Expected>\",\"generation\":\"u64\",\"reason\":\"String\",\"resume_report\":\"Option<String>\",\"resume_trigger\":\"Option<String>\",\"seat_ready\":\"Option<bool>\",\"session\":\"Option<String>\",\"thread\":\"String\"},\"operation\":\"assign\",\"required_facts\":[\"authenticated\",\"manage\"]},{\"fields\":{\"generation\":\"u64\",\"peer_recall\":\"Option<bool>\",\"session\":\"String\",\"thread\":\"String\"},\"operation\":\"return_thread\",\"required_facts\":[\"authenticated\",\"manage\"]},{\"fields\":{\"expected\":\"crate::journal::Expected\",\"task\":\"String\"},\"operation\":\"take\",\"required_facts\":[\"authenticated\",\"session\",\"work\",\"routed\"]},{\"fields\":{\"commit\":\"Option<String>\",\"evidence\":\"Vec<crate::journal::Evidence>\",\"expected\":\"crate::journal::Expected\",\"gate\":\"Option<crate::journal::Gate>\",\"sortie\":\"String\",\"summary\":\"String\",\"task\":\"String\"},\"operation\":\"report\",\"required_facts\":[\"authenticated\",\"session\",\"work\",\"routed\"]},{\"fields\":{\"commit\":\"Option<String>\",\"expected\":\"crate::journal::Expected\",\"reason\":\"String\",\"resume_when\":\"String\",\"sortie\":\"String\",\"task\":\"String\",\"uncertain\":\"bool\",\"worker_idle\":\"Option<super::types::WorkerIdle>\",\"worker_limit\":\"Option<super::types::WorkerLimit>\"},\"operation\":\"wait\",\"required_facts\":[\"authenticated\",\"session\",\"work\",\"routed\"]},{\"fields\":{\"evidence\":\"Vec<crate::journal::Evidence>\",\"expected\":\"crate::journal::Expected\",\"report\":\"String\",\"summary\":\"String\",\"task\":\"String\",\"verdict\":\"crate::journal::Verdict\"},\"operation\":\"assess\",\"required_facts\":[\"authenticated\",\"assess\"]},{\"fields\":{\"consumer\":\"String\",\"expected\":\"crate::journal::Expected\",\"reason\":\"String\",\"requirements\":\"String\",\"task\":\"String\",\"title\":\"String\"},\"operation\":\"revise\",\"required_facts\":[\"authenticated\",\"manage\"]},{\"fields\":{\"expected\":\"crate::journal::Expected\",\"reason\":\"String\",\"task\":\"String\"},\"operation\":\"cancel\",\"required_facts\":[\"authenticated\",\"manage\"]},{\"fields\":{\"comment\":\"String\",\"digest\":\"String\",\"thread\":\"String\"},\"operation\":\"acknowledge\",\"required_facts\":[\"authenticated\",\"participant\"]},{\"fields\":{\"basis\":\"super::wiki::Basis\",\"critique\":\"super::wiki::Critique\",\"markdown\":\"String\",\"thread\":\"String\",\"title\":\"String\"},\"operation\":\"propose\",\"required_facts\":[\"authenticated\",\"participant\",\"basis\",\"covered\",\"previous\"]},{\"fields\":{\"proposal\":\"String\",\"review\":\"super::wiki::Review\",\"thread\":\"String\"},\"operation\":\"review\",\"required_facts\":[\"authenticated\",\"participant\",\"proposal\"]},{\"fields\":{\"dispositions\":\"Vec<super::wiki::Disposition>\",\"review\":\"String\",\"thread\":\"String\"},\"operation\":\"dispose\",\"required_facts\":[\"authenticated\",\"participant\",\"disposer\",\"proposal\"]},{\"fields\":{\"digest\":\"String\",\"proposal\":\"String\",\"thread\":\"String\"},\"operation\":\"publish\",\"required_facts\":[\"authenticated\",\"publish\",\"basis\",\"covered\",\"proposal\",\"previous\",\"reviewed\",\"decisions\"]},{\"fields\":{\"reason\":\"String\",\"thread\":\"String\"},\"operation\":\"dismiss\",\"required_facts\":[\"authenticated\",\"manage\"]},{\"fields\":{\"capabilities\":\"Vec<Capability>\",\"reason\":\"String\",\"role\":\"String\",\"scope\":\"super::types::Scope\",\"sessions\":\"Vec<String>\",\"source\":\"crate::journal::Source\"},\"operation\":\"commission\",\"required_facts\":[\"authenticated\",\"commander\"]},{\"fields\":{\"commission\":\"String\",\"reason\":\"String\"},\"operation\":\"revoke_commission\",\"required_facts\":[\"authenticated\",\"commander\"]},{\"fields\":{\"commission\":\"String\",\"evidence\":\"Vec<crate::journal::Evidence>\",\"generation\":\"u64\",\"reason\":\"String\",\"session\":\"String\"},\"operation\":\"bind\",\"required_facts\":[\"authenticated\",\"lifecycle\",\"enrolled\"]},{\"fields\":{\"attention\":\"super::types::Attention\",\"basis\":\"super::wiki::Basis\",\"evidence\":\"Vec<crate::journal::Evidence>\",\"links\":\"Vec<super::types::Target>\",\"next\":\"String\",\"summary\":\"String\",\"thread\":\"String\",\"title\":\"String\"},\"operation\":\"frame\",\"required_facts\":[\"authenticated\",\"manage\",\"basis\",\"covered\",\"previous\"]},{\"fields\":{\"about\":\"Option<super::types::QuestionSubject>\",\"affects\":\"Vec<super::types::Target>\",\"basis\":\"super::wiki::Basis\",\"body\":\"String\",\"evidence_html\":\"Option<String>\",\"grounds\":\"Option<String>\",\"images\":\"Option<Vec<String>>\",\"in_reply_to\":\"Option<String>\",\"options\":\"Vec<String>\",\"reply_digest\":\"Option<String>\",\"respondent\":\"String\",\"supersedes\":\"Option<String>\",\"tailscale\":\"Option<Box<super::tailscale::Effect>>\",\"thread\":\"String\"},\"operation\":\"question\",\"required_facts\":[\"authenticated\",\"manage\",\"basis\",\"covered\",\"previous\"]},{\"fields\":{\"basis\":\"super::wiki::Basis\",\"body\":\"String\",\"image_releases\":\"Option<Vec<Option<String>>>\",\"images\":\"Option<Vec<String>>\",\"question\":\"String\",\"thread\":\"String\"},\"operation\":\"answer\",\"required_facts\":[\"authenticated\",\"participant\",\"respondent\",\"proposal\",\"basis\",\"covered\",\"previous\"]},{\"fields\":{\"basis\":\"super::wiki::Basis\",\"choice\":\"String\",\"comment\":\"String\",\"digest\":\"String\",\"question\":\"String\",\"rationale\":\"Option<String>\",\"reviewed\":\"Option<Vec<String>>\",\"thread\":\"String\"},\"operation\":\"recognize_answer\",\"required_facts\":[\"authenticated\",\"session\",\"manage\",\"basis\",\"covered\",\"previous\",\"proposal\"]},{\"fields\":{\"question\":\"String\",\"reason\":\"String\",\"thread\":\"String\"},\"operation\":\"withdraw_question\",\"required_facts\":[\"authenticated\",\"manage\",\"proposal\"]},{\"fields\":{\"basis\":\"super::wiki::Basis\",\"intent\":\"String\",\"mission\":\"Option<String>\",\"mission_revision\":\"Option<u64>\",\"reason\":\"String\",\"repository\":\"Option<String>\",\"source\":\"crate::journal::Source\",\"thread\":\"String\",\"title\":\"String\"},\"operation\":\"interpret\",\"required_facts\":[\"authenticated\",\"create\",\"basis\",\"covered\",\"previous\"]},{\"fields\":{\"basis\":\"super::wiki::Basis\",\"consumer\":\"String\",\"in_reply_to\":\"Option<String>\",\"mission\":\"String\",\"mission_revision\":\"u64\",\"repository\":\"Option<String>\",\"requirements\":\"String\",\"session\":\"Option<String>\",\"thread\":\"String\",\"title\":\"String\"},\"operation\":\"work\",\"required_facts\":[\"authenticated\",\"create\",\"basis\",\"covered\",\"previous\"]},{\"fields\":{\"publication\":\"String\",\"reason\":\"String\",\"thread\":\"String\"},\"operation\":\"reconcile\",\"required_facts\":[\"authenticated\",\"manage\",\"proposal\"]},{\"fields\":{\"content_digest\":\"String\",\"evidence\":\"Vec<crate::journal::Evidence>\",\"source\":\"crate::journal::Source\"},\"operation\":\"attest_source\",\"required_facts\":[\"authenticated\",\"commander\"]},{\"fields\":{\"reason\":\"String\",\"seconds\":\"u64\",\"thread\":\"String\"},\"operation\":\"hold\",\"required_facts\":[\"authenticated\",\"manage\"]},{\"fields\":{\"edit_reading\":\"Option<super::types::ReadingEdit>\",\"readings\":\"Vec<super::types::Reading>\",\"settle_seconds\":\"Option<u64>\",\"unknown_seconds\":\"Option<u64>\",\"valid_seconds\":\"u64\"},\"operation\":\"observe\",\"required_facts\":[\"authenticated\",\"session\"]},{\"fields\":{\"report_sequence\":\"Option<u64>\",\"subjects\":\"Vec<String>\"},\"operation\":\"retract\",\"required_facts\":[\"authenticated\",\"session\"]},{\"fields\":{\"observed_at\":\"String\",\"reason\":\"String\",\"report_sequence\":\"u64\",\"reporter\":\"String\"},\"operation\":\"end_reporter\",\"required_facts\":[\"authenticated\",\"session\",\"manage\"]},{\"fields\":{\"body\":\"String\",\"comment\":\"String\",\"expected_digest\":\"Option<String>\",\"thread\":\"String\"},\"operation\":\"amend\",\"required_facts\":[\"authenticated\",\"participant\",\"author\"]},{\"fields\":{\"reason\":\"String\",\"remote\":\"Option<String>\",\"slug\":\"String\"},\"operation\":\"repository\",\"required_facts\":[\"authenticated\",\"manage\"]},{\"fields\":{\"area\":\"String\",\"display_title\":\"Option<String>\",\"mission\":\"String\",\"mission_revision\":\"Option<u64>\",\"previous\":\"Option<String>\",\"reason\":\"String\"},\"operation\":\"place_goal\",\"required_facts\":[\"authenticated\",\"manage\"]},{\"fields\":{\"body\":\"String\",\"deadline\":\"String\",\"outcome_kind\":\"Option<String>\",\"outcome_phase\":\"Option<String>\",\"outcome_reference\":\"Option<String>\",\"reply_digest\":\"Option<String>\",\"source\":\"String\",\"thread\":\"String\"},\"operation\":\"promise\",\"required_facts\":[\"authenticated\",\"participant\",\"session\"]},{\"fields\":{\"evidence\":\"Option<String>\",\"promise\":\"String\",\"reason\":\"Option<String>\",\"thread\":\"String\"},\"operation\":\"resolve_promise\",\"required_facts\":[\"authenticated\",\"participant\",\"session\",\"author\"]},{\"fields\":{\"outcome_kind\":\"Option<String>\",\"outcome_phase\":\"Option<String>\",\"outcome_reference\":\"Option<String>\",\"promise\":\"String\",\"thread\":\"String\"},\"operation\":\"rebind_promise\",\"required_facts\":[\"authenticated\",\"participant\",\"session\",\"author\"]},{\"fields\":{\"kind\":\"String\",\"reason\":\"Option<String>\",\"reference\":\"String\",\"source\":\"String\",\"thread\":\"String\"},\"operation\":\"message_outcome\",\"required_facts\":[\"authenticated\",\"participant\",\"session\"]},{\"fields\":{\"digest\":\"String\",\"reason\":\"String\",\"source\":\"String\",\"thread\":\"String\"},\"operation\":\"resolve_reply\",\"required_facts\":[\"authenticated\",\"participant\",\"session\"]},{\"fields\":{\"limit\":\"u64\",\"reason\":\"String\"},\"operation\":\"wip\",\"required_facts\":[\"authenticated\",\"commander\"]},{\"fields\":{\"digest\":\"String\",\"previous\":\"Option<String>\",\"source\":\"String\",\"spans\":\"Vec<super::partition::Span>\",\"thread\":\"String\"},\"operation\":\"partition\",\"required_facts\":[\"authenticated\",\"participant\",\"session\"]},{\"fields\":{\"hour\":\"u64\",\"minute\":\"u64\",\"period_hours\":\"u64\",\"reason\":\"String\"},\"operation\":\"retro\",\"required_facts\":[\"authenticated\",\"commander\"]},{\"fields\":{\"enabled\":\"bool\",\"expected\":\"u64\",\"reason\":\"String\",\"skip\":\"Vec<String>\"},\"operation\":\"seat_loop\",\"required_facts\":[\"authenticated\",\"commander\"]},{\"fields\":{\"destination\":\"String\",\"executor\":\"String\",\"expected\":\"Option<String>\",\"host\":\"String\",\"settings\":\"std::collections::BTreeMap<String, bool>\",\"slug\":\"String\"},\"operation\":\"release_target\",\"required_facts\":[\"authenticated\",\"commander\"]},{\"fields\":{\"destination\":\"String\",\"expected\":\"String\",\"revision\":\"String\",\"slug\":\"String\"},\"operation\":\"release\",\"required_facts\":[\"authenticated\",\"commander\"]},{\"fields\":{\"destination\":\"String\",\"host\":\"String\",\"release\":\"String\",\"slug\":\"String\",\"verified_revision\":\"String\"},\"operation\":\"release_claim\",\"required_facts\":[\"authenticated\",\"session\"]},{\"fields\":{\"claim\":\"String\",\"destination\":\"String\",\"host\":\"String\",\"observed\":\"String\",\"slug\":\"String\"},\"operation\":\"release_observation\",\"required_facts\":[\"authenticated\",\"session\"]}]";

/// A partial removal does not advance the report. Only removal of this subject
/// invalidates a single-subject edit. Other subjects come from the writer's transaction.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn edit_reading(same_reporter: bool, seen: Option<u64>, current: Option<u64>, listed: bool, present: bool) -> bool {
    (same_reporter && (seen == current)) && (listed == present)
}

/// Guard a delayed removal with the version read from the board.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn report_current(seen: u64, version: Option<u64>) -> bool {
    version == Some(seen)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Register,
    Grant,
    Revoke,
    Open,
    Discuss,
    Context,
    Comment,
    Assign,
    ReturnThread,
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
    Dismiss,
    Commission,
    RevokeCommission,
    Bind,
    Frame,
    Question,
    Answer,
    RecognizeAnswer,
    WithdrawQuestion,
    Interpret,
    Work,
    Reconcile,
    AttestSource,
    Hold,
    Observe,
    Retract,
    EndReporter,
    Amend,
    Repository,
    PlaceGoal,
    Promise,
    ResolvePromise,
    RebindPromise,
    MessageOutcome,
    ResolveReply,
    Wip,
    Partition,
    Retro,
    SeatLoop,
    ReleaseTarget,
    Release,
    ReleaseClaim,
    ReleaseObservation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Guard {
    Authenticated,
    Commander,
    Administrator,
    Session,
    Participant,
    Create,
    Work,
    Manage,
    Assess,
    Publish,
    Routed,
    Basis,
    Covered,
    Previous,
    Proposal,
    Reviewed,
    Decisions,
    Lifecycle,
    Enrolled,
    Respondent,
    Author,
    Disposer,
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

/// The facts a decision reads, one for each guard.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    pub authenticated: bool,
    pub commander: bool,
    pub administrator: bool,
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
    pub decisions: bool,
    pub lifecycle: bool,
    pub enrolled: bool,
    pub respondent: bool,
    pub author: bool,
    pub disposer: bool,
}

#[rustfmt::skip]
impl Facts {
    #[allow(dead_code)]
    pub fn get(&self, guard: Guard) -> bool {
        match guard {
            Guard::Authenticated => self.authenticated,
            Guard::Commander => self.commander,
            Guard::Administrator => self.administrator,
            Guard::Session => self.session,
            Guard::Participant => self.participant,
            Guard::Create => self.create,
            Guard::Work => self.work,
            Guard::Manage => self.manage,
            Guard::Assess => self.assess,
            Guard::Publish => self.publish,
            Guard::Routed => self.routed,
            Guard::Basis => self.basis,
            Guard::Covered => self.covered,
            Guard::Previous => self.previous,
            Guard::Proposal => self.proposal,
            Guard::Reviewed => self.reviewed,
            Guard::Decisions => self.decisions,
            Guard::Lifecycle => self.lifecycle,
            Guard::Enrolled => self.enrolled,
            Guard::Respondent => self.respondent,
            Guard::Author => self.author,
            Guard::Disposer => self.disposer,
        }
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn required(x: Action) -> Vec<Guard> {
    match x {
        Action::Register => vec![Guard::Administrator],
        Action::Grant => vec![Guard::Administrator],
        Action::Revoke => vec![Guard::Administrator],
        Action::Commission => vec![Guard::Commander],
        Action::RevokeCommission => vec![Guard::Commander],
        Action::AttestSource => vec![Guard::Commander],
        Action::Wip => vec![Guard::Commander],
        Action::Retro => vec![Guard::Commander],
        Action::SeatLoop => vec![Guard::Commander],
        Action::ReleaseTarget => vec![Guard::Commander],
        Action::Release => vec![Guard::Commander],
        Action::ReleaseClaim => vec![Guard::Session],
        Action::ReleaseObservation => vec![Guard::Session],
        Action::Bind => vec![Guard::Lifecycle, Guard::Enrolled],
        Action::Frame => vec![Guard::Manage, Guard::Basis, Guard::Covered, Guard::Previous],
        Action::Question => vec![Guard::Manage, Guard::Basis, Guard::Covered, Guard::Previous],
        Action::RecognizeAnswer => vec![Guard::Session, Guard::Manage, Guard::Basis, Guard::Covered, Guard::Previous, Guard::Proposal],
        Action::Answer => vec![Guard::Participant, Guard::Respondent, Guard::Proposal, Guard::Basis, Guard::Covered, Guard::Previous],
        Action::Interpret => vec![Guard::Create, Guard::Basis, Guard::Covered, Guard::Previous],
        Action::Work => vec![Guard::Create, Guard::Basis, Guard::Covered, Guard::Previous],
        Action::Reconcile => vec![Guard::Manage, Guard::Proposal],
        Action::WithdrawQuestion => vec![Guard::Manage, Guard::Proposal],
        Action::Open => vec![Guard::Create],
        Action::Discuss => vec![Guard::Create],
        Action::Context => vec![Guard::Manage],
        Action::Assign => vec![Guard::Manage],
        Action::ReturnThread => vec![Guard::Manage],
        Action::Revise => vec![Guard::Manage],
        Action::Cancel => vec![Guard::Manage],
        Action::Hold => vec![Guard::Manage],
        Action::Repository => vec![Guard::Manage],
        Action::PlaceGoal => vec![Guard::Manage],
        Action::Dismiss => vec![Guard::Manage],
        Action::Comment => vec![Guard::Participant],
        Action::Acknowledge => vec![Guard::Participant],
        Action::Promise => vec![Guard::Participant, Guard::Session],
        Action::MessageOutcome => vec![Guard::Participant, Guard::Session],
        Action::ResolveReply => vec![Guard::Participant, Guard::Session],
        Action::Partition => vec![Guard::Participant, Guard::Session],
        Action::ResolvePromise => vec![Guard::Participant, Guard::Session, Guard::Author],
        Action::RebindPromise => vec![Guard::Participant, Guard::Session, Guard::Author],
        Action::Observe => vec![Guard::Session],
        Action::Retract => vec![Guard::Session],
        Action::EndReporter => vec![Guard::Session, Guard::Manage],
        Action::Amend => vec![Guard::Participant, Guard::Author],
        Action::Review => vec![Guard::Participant, Guard::Proposal],
        Action::Dispose => vec![Guard::Participant, Guard::Disposer, Guard::Proposal],
        Action::Assess => vec![Guard::Assess],
        Action::Propose => vec![Guard::Participant, Guard::Basis, Guard::Covered, Guard::Previous],
        Action::Publish => vec![Guard::Publish, Guard::Basis, Guard::Covered, Guard::Proposal, Guard::Previous, Guard::Reviewed, Guard::Decisions],
        Action::Take => vec![Guard::Session, Guard::Work, Guard::Routed],
        Action::Report => vec![Guard::Session, Guard::Work, Guard::Routed],
        Action::Wait => vec![Guard::Session, Guard::Work, Guard::Routed],
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn guard_capability(x: Guard) -> Option<Capability> {
    match x {
        Guard::Create => Some(Capability::Create),
        Guard::Work => Some(Capability::Work),
        Guard::Manage => Some(Capability::Manage),
        Guard::Assess => Some(Capability::Assess),
        Guard::Publish => Some(Capability::Publish),
        _ => None,
    }
}

/// The delegated capability an action's decision rests on, if its rule names one.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn action_capability(a: Action) -> Option<Capability> {
    (&required(a)).iter().find_map(|&a_1| guard_capability(a_1))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn allowed(action: Action, facts: &Facts) -> bool {
    facts.authenticated && (&required(action)).iter().all(|&a| facts.get(a))
}

/// Names no session may register under: the person, the server's own posts and the key file.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn reserved(name: &str) -> bool {
    ((*name == *(&"commander".to_owned())) || (*name == *(&"controller".to_owned()))) || (*name == *(&"administration".to_owned()))
}

/// Whether an actor counts as a session: it is registered, and not under a reserved name, which an
/// older store may hold as a registered session.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn session_actor(name: &str, registered: bool) -> bool {
    !reserved(name) && registered
}

/// Whether a request's `acting` stands. A request by the administration key names the session on
/// whose behalf it is made and carries that session's own credential; no other request names one.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn acting_stands(administration: bool, named: bool, proved: bool) -> bool {
    ((administration && named) && proved) || (!administration && !named)
}

/// A recorded ended worker grant can recover its task route only if no later assignment
/// supersedes the end. The identity and scoped grant are facts read from the store.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn recover_worker_route(worker: bool, scope_matches: bool, ended: bool, later_assignment: bool) -> bool {
    ((worker && scope_matches) && ended) && !later_assignment
}

/// A return is valid only for the session and route generation the caller observed.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn return_route(same_session: bool, same_generation: bool) -> bool {
    same_session && same_generation
}

/// An assignment observed at or below the current generation commits on the current one, so a return in between does not reject it.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn assign_wins(observed: u64, current: u64) -> bool {
    observed <= current
}

/// A fresh automatic seat may assign only a task still ready at commit.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn seat_assign_allowed(seat: bool, ready: bool) -> bool {
    !seat || ready
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn granted(actor: bool, scope: bool, capability: bool, revoked: bool) -> bool {
    ((actor && scope) && capability) && !revoked
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn commissioned(actor: bool, scope: bool, capability: bool, revoked: bool, generation: bool, enrolled: bool) -> bool {
    (granted(actor, scope, capability, revoked) && generation) && enrolled
}

/// The session a view names as judge: the seat's holder, and the named consumer while nobody can
/// judge from the seat, which the pulse marks as a former main: the main seat is vacant, or the live
/// main delivered the report itself (`own`).
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn shown_judge(named: &str, held: bool, own: bool, live: &Option<String>) -> String {
    if held && !own {
        match live {
            Some(main) => main.to_owned(),
            None => named.to_owned(),
        }
    } else {
        named.to_owned()
    }
}

/// Whether the actor may assess a report. `named`: the actor is the consumer the task names;
/// `held`: that consumer held the main role; `live`: the actor is the live main; `reporter`: the actor
/// delivered the report. A main that inherits the seat never judges its own report.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn judges(named: bool, held: bool, live: bool, reporter: bool) -> bool {
    if held {
        live && (named || !reporter)
    } else {
        named
    }
}

/// Whether a recorded assessment was made from the task's judging seat, read after the fact:
/// `same`: its judge is the consumer the task names; `held`: that consumer held the main role;
/// `judgeHeld`: so did the judge. The guard admitted the judge when it assessed.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn seated(same: bool, held: bool, judge_held: bool) -> bool {
    same || (held && judge_held)
}

/// Main interprets prose. The record binds the interpretation to the offered options.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn recognizes(options: &[String], body: &str, choice: &str, reviewed: bool, explained: bool) -> bool {
    (!reviewed || explained) && (if options.is_empty() {
        *body == *choice
    } else {
        ((options.iter().filter(|&x| (*x == *choice)).cloned().collect::<Vec<_>>().len() as u64) == 1) && ((*body == *choice) || (!options.iter().any(|candidate| *candidate == *body) && explained))
    })
}

/// The caller parses the exact installation object ID and reads the report.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn installation_bound(options: &[String], install: bool, reported: bool, verbatim: bool) -> bool {
    (options.is_empty() || !install) || (reported && (verbatim || (((options.to_owned().len() as u64) == 2) && options.iter().any(|candidate| *candidate == *(&"Hold".to_owned())))))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn compatible_review(options: &[String], later: &str, choice: &str) -> bool {
    !options.iter().any(|candidate| *candidate == *later) || (*later == *choice)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewFacts {
    pub subject: bool,
    pub independent: bool,
    pub complete: bool,
    pub available: bool,
    pub disposed: bool,
    pub blockers: bool,
    pub commit_matches: bool,
    pub expects_head: bool,
    pub receipt_present: bool,
}

/// A review counts only for the same subject and the commit the task's report expects. When no
/// report expects a head and the review names none, no receipt is needed.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn review_eligible(r: &ReviewFacts) -> bool {
    ((((((r.subject && r.independent) && r.complete) && r.available) && r.disposed) && !r.blockers) && r.commit_matches) && (!r.expects_head || r.receipt_present)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn review_ready(needed: u64, eligible: u64, blockers: bool) -> bool {
    ((needed <= 2) && (eligible >= needed)) && !blockers
}

/// Who may settle a delivered finding: a holder of the publish grant, as before, or the author of
/// the proposal the review was delivered on, who delegated the review and integrates its findings.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn disposer(publish: bool, author: bool) -> bool {
    publish || author
}

/// Whether a review may be recorded with the commit it names. A review without a commit, or naming
/// the head its proposal now expects, is recorded; so is a candidate head no report of the task has
/// named yet, which counts only once a report names it. A head that a report named and that is no
/// longer expected is refused, so a review of a superseded head is never written as current.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn review_commit_recordable(names_commit: bool, matches_expected: bool, named_by_report: bool) -> bool {
    (!names_commit || matches_expected) || !named_by_report
}

/// A review is recorded with a block only when it names a finding, so every block can be settled
/// by a disposition of a delivered finding.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn block_names_finding(block_verdict: bool, findings_empty: bool) -> bool {
    !block_verdict || !findings_empty
}

/// A receipt is accepted when it is a nonblank pointer to the saved delivered result that no other
/// review of the proposal already cites, so one saved result backs one review. It need not be a
/// message of the proposal's conversation, whose coverage the proposal froze.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn receipt_accepted(nonblank: bool, cited: bool) -> bool {
    nonblank && !cited
}

/// A reading stands for the present only while its source keeps reporting: past its validity it
/// is shown as unknown, whatever level it last carried.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn fresh(age: u64, valid: u64) -> bool {
    age <= valid
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn peer_request(session: bool, main_route: bool, current_main: bool) -> bool {
    (session && main_route) && !current_main
}

/// A reply is owed until the assigned session responds or records a reasoned resolution.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn reply_owed(requested: bool, message_order: u64, reply_order: u64, resolution_order: u64) -> bool {
    (requested && (reply_order < message_order)) && (resolution_order < message_order)
}

/// A reply or resolution names both the message and the exact text it read.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn reply_matches(current_comment: &str, current_digest: &str, answered_comment: &str, answered_digest: &str) -> bool {
    (*current_comment == *answered_comment) && (*current_digest == *answered_digest)
}

/// A digest is a known version only when it is one of the message's stored text digests.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn known_version(versions: &[String], digest: &str) -> bool {
    versions.iter().any(|candidate| *candidate == *digest)
}

/// A plain comment can settle only the sole pending commander target that is unambiguous
/// from the conversation itself: the only commander text ever posted, or a pre-upgrade comment
/// without write-time receiver metadata answering an unamended target. A session acknowledgement
/// is not an input: it cannot prove which version an independently composed reply answered.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn plain_reply_settles(pending: u64, single_unamended: bool, legacy_unamended: bool) -> bool {
    (pending == 1) && (single_unamended || legacy_unamended)
}

/// A partition is fenced by the exact source, the preceding proposal and attachment scope.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn partition_basis(same_source: bool, same_previous: bool, text_only: bool) -> bool {
    (same_source && same_previous) && text_only
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn partition_span(cursor: u64, start: u64, finish: u64, total: u64) -> bool {
    ((cursor == start) && (start < finish)) && (finish <= total)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn partition_complete(finish: u64, total: u64) -> bool {
    finish == total
}

/// Destinations are an explicit unknown or an extant target; refusals need a reason.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn partition_destination(kind: &str, found: bool, empty_unknown: bool, has_reason: bool) -> bool {
    if *kind == *(&"unknown".to_owned()) {
        empty_unknown
    } else {
        (((((*kind == *(&"work".to_owned())) || (*kind == *(&"answered".to_owned()))) || (*kind == *(&"promise".to_owned()))) || (*kind == *(&"declined".to_owned()))) && found) && (!(*kind == *(&"declined".to_owned())) || has_reason)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoricalSource {
    Unknown,
    Dated,
    Reusable,
}

/// A matching prefix can be reused across work times only if no row has any amendment.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn historical_source(count: bool, last: bool, digest: bool, edited: bool) -> HistoricalSource {
    if (count && last) && digest {
        if edited {
            HistoricalSource::Dated
        } else {
            HistoricalSource::Reusable
        }
    } else {
        HistoricalSource::Unknown
    }
}

/// A key whose stored bytes differ from the new request replays only a question, when both are
/// questions, from the same request-level fields such as the actor the credential proved, and when
/// the only command fields that differ (`command`) are what the ask read: the basis and the stale
/// question it chose to replace, which a retry after an answer or a new message reads again. The
/// text, alternatives, respondent, evidence, subject and conversation are the decision itself.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn replays(question: bool, request: &[String], command: &[String]) -> bool {
    (question && request.is_empty()) && command.iter().all(|field| ((*field == *(&"basis".to_owned())) || (*field == *(&"supersedes".to_owned()))))
}

/// Where the proxy says a forwarded request began: on this machine, on another, or without one
/// readable address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Unknown,
    Here,
    Elsewhere,
}

/// How the identity route answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Identity {
    Credential,
    Nobody,
    Foreign,
}

/// The identity route gives the commander credential only to the workspace's own page, forwarded by
/// the proxy from another machine under exactly the configured login. The proxy names the machine
/// owner for every connection that starts on its own machine, whichever local account opened it.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn identity(proxied: bool, login: &Option<String>, sent: &[String], source: Source, origin: bool, site: bool) -> Identity {
    match login {
        Some(name) => {
            if !((proxied && (*sent == *(&vec![name.to_owned()]))) && (source == Source::Elsewhere)) {
                Identity::Nobody
            } else if origin && site {
                Identity::Credential
            } else {
                Identity::Foreign
            }
        }
        None => Identity::Nobody,
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Action {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Register" => Self::Register,
            "Grant" => Self::Grant,
            "Revoke" => Self::Revoke,
            "Open" => Self::Open,
            "Discuss" => Self::Discuss,
            "Context" => Self::Context,
            "Comment" => Self::Comment,
            "Assign" => Self::Assign,
            "ReturnThread" => Self::ReturnThread,
            "Take" => Self::Take,
            "Report" => Self::Report,
            "Wait" => Self::Wait,
            "Assess" => Self::Assess,
            "Revise" => Self::Revise,
            "Cancel" => Self::Cancel,
            "Acknowledge" => Self::Acknowledge,
            "Propose" => Self::Propose,
            "Review" => Self::Review,
            "Dispose" => Self::Dispose,
            "Publish" => Self::Publish,
            "Dismiss" => Self::Dismiss,
            "Commission" => Self::Commission,
            "RevokeCommission" => Self::RevokeCommission,
            "Bind" => Self::Bind,
            "Frame" => Self::Frame,
            "Question" => Self::Question,
            "Answer" => Self::Answer,
            "RecognizeAnswer" => Self::RecognizeAnswer,
            "WithdrawQuestion" => Self::WithdrawQuestion,
            "Interpret" => Self::Interpret,
            "Work" => Self::Work,
            "Reconcile" => Self::Reconcile,
            "AttestSource" => Self::AttestSource,
            "Hold" => Self::Hold,
            "Observe" => Self::Observe,
            "Retract" => Self::Retract,
            "EndReporter" => Self::EndReporter,
            "Amend" => Self::Amend,
            "Repository" => Self::Repository,
            "PlaceGoal" => Self::PlaceGoal,
            "Promise" => Self::Promise,
            "ResolvePromise" => Self::ResolvePromise,
            "RebindPromise" => Self::RebindPromise,
            "MessageOutcome" => Self::MessageOutcome,
            "ResolveReply" => Self::ResolveReply,
            "Wip" => Self::Wip,
            "Partition" => Self::Partition,
            "Retro" => Self::Retro,
            "SeatLoop" => Self::SeatLoop,
            "ReleaseTarget" => Self::ReleaseTarget,
            "Release" => Self::Release,
            "ReleaseClaim" => Self::ReleaseClaim,
            "ReleaseObservation" => Self::ReleaseObservation,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Register => serde_json::json!(["Register"]),
            Self::Grant => serde_json::json!(["Grant"]),
            Self::Revoke => serde_json::json!(["Revoke"]),
            Self::Open => serde_json::json!(["Open"]),
            Self::Discuss => serde_json::json!(["Discuss"]),
            Self::Context => serde_json::json!(["Context"]),
            Self::Comment => serde_json::json!(["Comment"]),
            Self::Assign => serde_json::json!(["Assign"]),
            Self::ReturnThread => serde_json::json!(["ReturnThread"]),
            Self::Take => serde_json::json!(["Take"]),
            Self::Report => serde_json::json!(["Report"]),
            Self::Wait => serde_json::json!(["Wait"]),
            Self::Assess => serde_json::json!(["Assess"]),
            Self::Revise => serde_json::json!(["Revise"]),
            Self::Cancel => serde_json::json!(["Cancel"]),
            Self::Acknowledge => serde_json::json!(["Acknowledge"]),
            Self::Propose => serde_json::json!(["Propose"]),
            Self::Review => serde_json::json!(["Review"]),
            Self::Dispose => serde_json::json!(["Dispose"]),
            Self::Publish => serde_json::json!(["Publish"]),
            Self::Dismiss => serde_json::json!(["Dismiss"]),
            Self::Commission => serde_json::json!(["Commission"]),
            Self::RevokeCommission => serde_json::json!(["RevokeCommission"]),
            Self::Bind => serde_json::json!(["Bind"]),
            Self::Frame => serde_json::json!(["Frame"]),
            Self::Question => serde_json::json!(["Question"]),
            Self::Answer => serde_json::json!(["Answer"]),
            Self::RecognizeAnswer => serde_json::json!(["RecognizeAnswer"]),
            Self::WithdrawQuestion => serde_json::json!(["WithdrawQuestion"]),
            Self::Interpret => serde_json::json!(["Interpret"]),
            Self::Work => serde_json::json!(["Work"]),
            Self::Reconcile => serde_json::json!(["Reconcile"]),
            Self::AttestSource => serde_json::json!(["AttestSource"]),
            Self::Hold => serde_json::json!(["Hold"]),
            Self::Observe => serde_json::json!(["Observe"]),
            Self::Retract => serde_json::json!(["Retract"]),
            Self::EndReporter => serde_json::json!(["EndReporter"]),
            Self::Amend => serde_json::json!(["Amend"]),
            Self::Repository => serde_json::json!(["Repository"]),
            Self::PlaceGoal => serde_json::json!(["PlaceGoal"]),
            Self::Promise => serde_json::json!(["Promise"]),
            Self::ResolvePromise => serde_json::json!(["ResolvePromise"]),
            Self::RebindPromise => serde_json::json!(["RebindPromise"]),
            Self::MessageOutcome => serde_json::json!(["MessageOutcome"]),
            Self::ResolveReply => serde_json::json!(["ResolveReply"]),
            Self::Wip => serde_json::json!(["Wip"]),
            Self::Partition => serde_json::json!(["Partition"]),
            Self::Retro => serde_json::json!(["Retro"]),
            Self::SeatLoop => serde_json::json!(["SeatLoop"]),
            Self::ReleaseTarget => serde_json::json!(["ReleaseTarget"]),
            Self::Release => serde_json::json!(["Release"]),
            Self::ReleaseClaim => serde_json::json!(["ReleaseClaim"]),
            Self::ReleaseObservation => serde_json::json!(["ReleaseObservation"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Guard {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Authenticated" => Self::Authenticated,
            "Commander" => Self::Commander,
            "Administrator" => Self::Administrator,
            "Session" => Self::Session,
            "Participant" => Self::Participant,
            "Create" => Self::Create,
            "Work" => Self::Work,
            "Manage" => Self::Manage,
            "Assess" => Self::Assess,
            "Publish" => Self::Publish,
            "Routed" => Self::Routed,
            "Basis" => Self::Basis,
            "Covered" => Self::Covered,
            "Previous" => Self::Previous,
            "Proposal" => Self::Proposal,
            "Reviewed" => Self::Reviewed,
            "Decisions" => Self::Decisions,
            "Lifecycle" => Self::Lifecycle,
            "Enrolled" => Self::Enrolled,
            "Respondent" => Self::Respondent,
            "Author" => Self::Author,
            "Disposer" => Self::Disposer,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Authenticated => serde_json::json!(["Authenticated"]),
            Self::Commander => serde_json::json!(["Commander"]),
            Self::Administrator => serde_json::json!(["Administrator"]),
            Self::Session => serde_json::json!(["Session"]),
            Self::Participant => serde_json::json!(["Participant"]),
            Self::Create => serde_json::json!(["Create"]),
            Self::Work => serde_json::json!(["Work"]),
            Self::Manage => serde_json::json!(["Manage"]),
            Self::Assess => serde_json::json!(["Assess"]),
            Self::Publish => serde_json::json!(["Publish"]),
            Self::Routed => serde_json::json!(["Routed"]),
            Self::Basis => serde_json::json!(["Basis"]),
            Self::Covered => serde_json::json!(["Covered"]),
            Self::Previous => serde_json::json!(["Previous"]),
            Self::Proposal => serde_json::json!(["Proposal"]),
            Self::Reviewed => serde_json::json!(["Reviewed"]),
            Self::Decisions => serde_json::json!(["Decisions"]),
            Self::Lifecycle => serde_json::json!(["Lifecycle"]),
            Self::Enrolled => serde_json::json!(["Enrolled"]),
            Self::Respondent => serde_json::json!(["Respondent"]),
            Self::Author => serde_json::json!(["Author"]),
            Self::Disposer => serde_json::json!(["Disposer"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Capability {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Create" => Self::Create,
            "Work" => Self::Work,
            "Manage" => Self::Manage,
            "Assess" => Self::Assess,
            "Publish" => Self::Publish,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Create => serde_json::json!(["Create"]),
            Self::Work => serde_json::json!(["Work"]),
            Self::Manage => serde_json::json!(["Manage"]),
            Self::Assess => serde_json::json!(["Assess"]),
            Self::Publish => serde_json::json!(["Publish"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Facts {
    fn read(value: &serde_json::Value) -> Self {
        Self { authenticated: crate::test_lean::Case::read(&value[0]), commander: crate::test_lean::Case::read(&value[1]), administrator: crate::test_lean::Case::read(&value[2]), session: crate::test_lean::Case::read(&value[3]), participant: crate::test_lean::Case::read(&value[4]), create: crate::test_lean::Case::read(&value[5]), work: crate::test_lean::Case::read(&value[6]), manage: crate::test_lean::Case::read(&value[7]), assess: crate::test_lean::Case::read(&value[8]), publish: crate::test_lean::Case::read(&value[9]), routed: crate::test_lean::Case::read(&value[10]), basis: crate::test_lean::Case::read(&value[11]), covered: crate::test_lean::Case::read(&value[12]), previous: crate::test_lean::Case::read(&value[13]), proposal: crate::test_lean::Case::read(&value[14]), reviewed: crate::test_lean::Case::read(&value[15]), decisions: crate::test_lean::Case::read(&value[16]), lifecycle: crate::test_lean::Case::read(&value[17]), enrolled: crate::test_lean::Case::read(&value[18]), respondent: crate::test_lean::Case::read(&value[19]), author: crate::test_lean::Case::read(&value[20]), disposer: crate::test_lean::Case::read(&value[21]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([self.authenticated, self.commander, self.administrator, self.session, self.participant, self.create, self.work, self.manage, self.assess, self.publish, self.routed, self.basis, self.covered, self.previous, self.proposal, self.reviewed, self.decisions, self.lifecycle, self.enrolled, self.respondent, self.author, self.disposer])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for ReviewFacts {
    fn read(value: &serde_json::Value) -> Self {
        Self { subject: crate::test_lean::Case::read(&value[0]), independent: crate::test_lean::Case::read(&value[1]), complete: crate::test_lean::Case::read(&value[2]), available: crate::test_lean::Case::read(&value[3]), disposed: crate::test_lean::Case::read(&value[4]), blockers: crate::test_lean::Case::read(&value[5]), commit_matches: crate::test_lean::Case::read(&value[6]), expects_head: crate::test_lean::Case::read(&value[7]), receipt_present: crate::test_lean::Case::read(&value[8]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.subject), crate::test_lean::Case::show(&self.independent), crate::test_lean::Case::show(&self.complete), crate::test_lean::Case::show(&self.available), crate::test_lean::Case::show(&self.disposed), crate::test_lean::Case::show(&self.blockers), crate::test_lean::Case::show(&self.commit_matches), crate::test_lean::Case::show(&self.expects_head), crate::test_lean::Case::show(&self.receipt_present)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for HistoricalSource {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Unknown" => Self::Unknown,
            "Dated" => Self::Dated,
            "Reusable" => Self::Reusable,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Unknown => serde_json::json!(["Unknown"]),
            Self::Dated => serde_json::json!(["Dated"]),
            Self::Reusable => serde_json::json!(["Reusable"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Source {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Unknown" => Self::Unknown,
            "Here" => Self::Here,
            "Elsewhere" => Self::Elsewhere,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Unknown => serde_json::json!(["Unknown"]),
            Self::Here => serde_json::json!(["Here"]),
            Self::Elsewhere => serde_json::json!(["Elsewhere"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Identity {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Credential" => Self::Credential,
            "Nobody" => Self::Nobody,
            "Foreign" => Self::Foreign,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Credential => serde_json::json!(["Credential"]),
            Self::Nobody => serde_json::json!(["Nobody"]),
            Self::Foreign => serde_json::json!(["Foreign"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "edit_reading" => edit_reading(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4])).show(),
        "report_current" => report_current(Case::read(&args[0]), Case::read(&args[1])).show(),
        "required" => required(Case::read(&args[0])).show(),
        "guard_capability" => guard_capability(Case::read(&args[0])).show(),
        "action_capability" => action_capability(Case::read(&args[0])).show(),
        "allowed" => allowed(Case::read(&args[0]), &<Facts>::read(&args[1])).show(),
        "reserved" => reserved(&<String>::read(&args[0])).show(),
        "session_actor" => session_actor(&<String>::read(&args[0]), Case::read(&args[1])).show(),
        "acting_stands" => acting_stands(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "recover_worker_route" => recover_worker_route(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "return_route" => return_route(Case::read(&args[0]), Case::read(&args[1])).show(),
        "assign_wins" => assign_wins(Case::read(&args[0]), Case::read(&args[1])).show(),
        "seat_assign_allowed" => seat_assign_allowed(Case::read(&args[0]), Case::read(&args[1])).show(),
        "granted" => granted(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "commissioned" => commissioned(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5])).show(),
        "shown_judge" => shown_judge(&<String>::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), &<Option<String>>::read(&args[3])).show(),
        "judges" => judges(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "seated" => seated(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "recognizes" => recognizes(&<Vec<String>>::read(&args[0]), &<String>::read(&args[1]), &<String>::read(&args[2]), Case::read(&args[3]), Case::read(&args[4])).show(),
        "installation_bound" => installation_bound(&<Vec<String>>::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "compatible_review" => compatible_review(&<Vec<String>>::read(&args[0]), &<String>::read(&args[1]), &<String>::read(&args[2])).show(),
        "review_eligible" => review_eligible(&<ReviewFacts>::read(&args[0])).show(),
        "review_ready" => review_ready(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "disposer" => disposer(Case::read(&args[0]), Case::read(&args[1])).show(),
        "review_commit_recordable" => review_commit_recordable(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "block_names_finding" => block_names_finding(Case::read(&args[0]), Case::read(&args[1])).show(),
        "receipt_accepted" => receipt_accepted(Case::read(&args[0]), Case::read(&args[1])).show(),
        "fresh" => fresh(Case::read(&args[0]), Case::read(&args[1])).show(),
        "peer_request" => peer_request(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "reply_owed" => reply_owed(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "reply_matches" => reply_matches(&<String>::read(&args[0]), &<String>::read(&args[1]), &<String>::read(&args[2]), &<String>::read(&args[3])).show(),
        "known_version" => known_version(&<Vec<String>>::read(&args[0]), &<String>::read(&args[1])).show(),
        "plain_reply_settles" => plain_reply_settles(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "partition_basis" => partition_basis(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "partition_span" => partition_span(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "partition_complete" => partition_complete(Case::read(&args[0]), Case::read(&args[1])).show(),
        "partition_destination" => partition_destination(&<String>::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "historical_source" => historical_source(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "replays" => replays(Case::read(&args[0]), &<Vec<String>>::read(&args[1]), &<Vec<String>>::read(&args[2])).show(),
        "identity" => identity(Case::read(&args[0]), &<Option<String>>::read(&args[1]), &<Vec<String>>::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5])).show(),
        _ => return None,
    })
}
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
        request_reply: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reply_digest: Option<String>,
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
    Dismiss {
        thread: String,
        reason: String,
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
        in_reply_to: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reply_digest: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        about: Option<super::types::QuestionSubject>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        grounds: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        images: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        evidence_html: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tailscale: Option<Box<super::tailscale::Effect>>,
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
    },
    Reconcile {
        thread: String,
        publication: String,
        reason: String,
    },
    AttestSource {
        source: crate::journal::Source,
        content_digest: String,
        evidence: Vec<crate::journal::Evidence>,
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
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reply_digest: Option<String>,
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
    Partition {
        thread: String,
        source: String,
        digest: String,
        previous: Option<String>,
        spans: Vec<super::partition::Span>,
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
        reason: String,
        expected: u64,
    },
    ReleaseTarget {
        slug: String,
        destination: String,
        host: String,
        executor: String,
        settings: std::collections::BTreeMap<String, bool>,
        expected: Option<String>,
    },
    Release {
        slug: String,
        destination: String,
        expected: String,
        revision: String,
    },
    ReleaseClaim {
        slug: String,
        destination: String,
        host: String,
        release: String,
        verified_revision: String,
    },
    ReleaseObservation {
        slug: String,
        destination: String,
        host: String,
        claim: String,
        observed: String,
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
            Self::Dismiss { .. } => Action::Dismiss,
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
            Self::AttestSource { .. } => Action::AttestSource,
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
            Self::Partition { .. } => Action::Partition,
            Self::Retro { .. } => Action::Retro,
            Self::SeatLoop { .. } => Action::SeatLoop,
            Self::ReleaseTarget { .. } => Action::ReleaseTarget,
            Self::Release { .. } => Action::Release,
            Self::ReleaseClaim { .. } => Action::ReleaseClaim,
            Self::ReleaseObservation { .. } => Action::ReleaseObservation,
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
            Self::Dismiss { thread, .. } => Some(thread),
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
            Self::AttestSource { .. } => None,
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
            Self::Partition { thread, .. } => Some(thread),
            Self::Retro { .. } => None,
            Self::SeatLoop { .. } => None,
            Self::ReleaseTarget { .. } => None,
            Self::Release { .. } => None,
            Self::ReleaseClaim { .. } => None,
            Self::ReleaseObservation { .. } => None,
        }
    }
}
