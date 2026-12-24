// Generated from journal/spec/Delivery.lean.
pub const RULES: &str = "Input is typed into a receiver's pane through overlord. A receiver is ready when overlord answered, exactly one pane runs the registered provider session, and that pane is certainly identified, idle and without an open question. A session on another machine is addressed the same way through overlord's peers: input is sent only to the one answering host that holds the session, it waits while its host does not answer, and two hosts holding it reads as ambiguous with nothing sent. A conversation with a hold is due once its oldest unread input has waited that long or a non-automated author has written unread input; without a hold it is always due. An author is automated when its session's engine is one of ac's reporter kinds, watch and systemd. An unread commander message takes precedence over an idle reminder to main. One typed text holds the oldest unread messages of one due conversation, at most fifty and at most 12288 bytes; a message too large to type alone is replaced by a line naming it. The attempt and the acknowledgement of its messages are recorded before the request, and an attempt is never typed again. A session receives no second text while an attempt is unseen and younger than thirty seconds. An attempt is seen when a certainly identified pane of its session shows a request naming it. A receiver holds the latest text it was given of each message: an amended message it has not received leaves once with its latest text, and one it already holds is owed once more, as a correction that names what it replaces. An acknowledgement made by hand names the text that was read and never lowers what the receiver holds, and a refused attempt takes back only the text it gave, never a text the receiver acknowledged by hand. Input the commander wrote for a session whose adapter reports a character limit is also handed, as context and never typed, to that session's own hook at a stop or a tool boundary that no subagent raised; the claim is granted to the registered provider session with unread input and no attempt in flight, and its text stays under the adapter's limit and starts with a line stating who posted it, where and when. A worker session's comment is a conversation record: it is never typed to any session and stays readable in the conversation, except a report or wait notice identified by its structured source kind which is typed once to the current main; a worker asks through its report or wait notice, an open promise (show only), or an answer; only the commander's, the current main's, automated, non-session system comments, and report or wait notices to main are typed, with an answer to the current main's question preempting suppression. On a main route a new holder inherits main’s exact delivery receipts and responses. A receipt alone leaves a reply owed. Resolving a reply preserves the instruction. Typing, work completion and knowledge incorporation are distinct.\n";

/// The direct service can explicitly throttle. An adapter's HTTP success still needs
/// a receipt before the event can be acknowledged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushOutcome {
    Delivered,
    Retry,
    Rejected,
    Uncertain,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn push_status(direct: bool, family: u64, status: u64) -> PushOutcome {
    if family == 2 {
        PushOutcome::Delivered
    } else if direct && (status == 429) {
        PushOutcome::Retry
    } else if family == 4 {
        PushOutcome::Rejected
    } else {
        PushOutcome::Uncertain
    }
}

/// One endpoint. Legacy adapters may report only sent. Compare each count directly
/// so no machine-width sum can turn malformed evidence into permission to resend.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn push_receipt(sent: Option<u64>, rejected: Option<u64>, unknown: Option<u64>, skipped: Option<u64>) -> PushOutcome {
    if sent.is_some_and(|x_6| (x_6 == 1)) {
        PushOutcome::Delivered
    } else if sent.is_some_and(|x| (x == 0)) && unknown.is_some_and(|x_1| (x_1 == 0)) {
        if rejected.is_some_and(|x_4| (x_4 == 0)) && skipped.is_some_and(|x_5| (x_5 == 1)) {
            PushOutcome::Retry
        } else if rejected.is_some_and(|x_2| (x_2 == 1)) && skipped.is_some_and(|x_3| (x_3 == 0)) {
            PushOutcome::Rejected
        } else {
            PushOutcome::Uncertain
        }
    } else {
        PushOutcome::Uncertain
    }
}

/// Of the selected task messages, OpenCode must read all. Other workers must
/// read main and commander texts posted or corrected during this sortie.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn needs_read_receipt(engine: &str, actor: &str, main: bool, taken: u64, written: u64) -> bool {
    (*engine == *(&"opencode".to_owned())) || ((main || (*actor == *(&"commander".to_owned()))) && (taken < written))
}

/// A conversation is due when a non-automated author wrote unread input (`direct`) or its
/// oldest unread input has waited at least the conversation's hold.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn due(hold: u64, age: u64, direct: bool) -> bool {
    direct || (hold <= age)
}

/// An author is automated when its session's engine is one of ac's own reporter kinds; every
/// other engine is an agent, so a new agent needs no change here.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn automated(engine: &str) -> bool {
    (*engine == *(&"watch".to_owned())) || (*engine == *(&"systemd".to_owned()))
}

/// A receiver gets its assigned conversation, and main also gets answers to questions it asked
/// in any conversation. Acknowledgements still belong to the receiver.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn recipient_eligible(assigned: bool, main_answer: bool, returned_unread: bool) -> bool {
    (assigned || main_answer) || returned_unread
}

/// Reconnect an interrupted read within its original two seconds. Times are
/// absolute milliseconds since the first attempt, never a new request budget.
/// The main session's hook passes fresh at Stop or when its error marker is empty.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn hook_retry(route: &str, fresh: bool, elapsed: u64) -> Option<u64> {
    if (*route == *(&"hook-replies".to_owned())) && fresh {
        if elapsed < 650 {
            Some(650)
        } else if elapsed < 1600 {
            Some(1600)
        } else {
            None
        }
    } else {
        None
    }
}

/// The one rule by which a hook forgets a told fault, whatever its kind:
/// it was seen to succeed and was last seen ten minutes or more ago.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn fault_forgotten(succeeded: bool, age: u64) -> bool {
    succeeded && (600 <= age)
}

/// A receiver never receives its own message, even when a return would otherwise redeliver it.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn not_own(actor: &str, recipient: &str) -> bool {
    !(*actor == *recipient)
}

/// Binds and revocations advance a main route by one generation per move.
/// An assignment followed by return starts a new route at the next generation.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn same_route(attempt: u64, current: u64, moves: u64, through_generation: u64) -> bool {
    (attempt == current.saturating_sub(moves)) && (through_generation < attempt)
}

/// The current text must still be held. A hand read needs its original main tenure.
/// A retained claim suppresses automatic retry even when its outcome is unknown.
/// Observation changes the label only. Undo removes the attempt and restores the old text.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn prior_evidence(held: bool, hand: bool, retained: bool, identity: bool, continuous: bool, observed: bool, hook: bool) -> String {
    if !held {
        "".to_owned()
    } else if hand {
        "acknowledged".to_owned()
    } else if !((retained && identity) && continuous) {
        "".to_owned()
    } else if hook {
        "hook".to_owned()
    } else if observed {
        "seen".to_owned()
    } else {
        "sent".to_owned()
    }
}

/// A claim records the request log's position, so once the attempt was seen or handed to a
/// hook a tenure of its session containing it proves main duty received the text whatever was
/// assigned later. An unobserved attempt, and one recorded before that, prove it by the route: the same main route, or a conversation still assigned
/// elsewhere at the attempt's generation, which only main's routes select for another session.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn as_main(logged: bool, in_tenure: bool, follows_main: bool, unbroken: bool, elsewhere: bool) -> bool {
    if logged {
        in_tenure
    } else if follows_main {
        unbroken
    } else {
        elsewhere
    }
}

/// Main duty's history is asked wherever a text is selected for main as main: a conversation
/// following main, and an answer to main on a conversation assigned elsewhere. A session's own
/// assigned conversation keeps its per-session reading.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn main_route(follows_main: bool, assigned: bool, main_answer: bool) -> bool {
    follows_main || (!assigned && main_answer)
}

/// An unobserved send is a receipt only on a conversation following main, where the page
/// shows it beside the text; elsewhere the next main is still sent the text.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn received(follows_main: bool, evidence: &str) -> bool {
    !(*evidence == *(&"".to_owned())) && (follows_main || !(*evidence == *(&"sent".to_owned())))
}

/// Main's own posts and exact receipts stay in history across relief, on each main route.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn incoming(duty: bool, own_post: bool, receipt: bool) -> bool {
    !(duty && (own_post || receipt))
}

/// Whether a message that is itself a task's report or wait still needs main. Every other notice
/// only refers to a report and keeps its own condition. `current`: the task is reported or waiting on
/// this one. `dropped`: an edit of the goal's intent reopened the task, so nobody decided on it.
/// `reviewed`: main recorded a review of it.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn awaited(current: bool, dropped: bool, reviewed: bool) -> bool {
    (current || dropped) && !reviewed
}

/// Retirement affects automatic delivery alone. Corrections and requests still need attention.
/// `moot`: the report or wait itself no longer needs main.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn retire_notice(amended: bool, requested: bool, ended_duty: bool, verdict: bool, finished: bool, moot: bool) -> bool {
    (!amended && !requested) && ((ended_duty || (verdict && finished)) || moot)
}

/// Replies and resolutions belong to the holder at the time of the response.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn responder(follows_main: bool, bound: bool, assigned: bool) -> bool {
    if follows_main {
        bound
    } else {
        assigned
    }
}

/// Worker is a registered non-main non-automated comment; main is write-time.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn worker_authored(session: bool, main: bool, engine: &str) -> bool {
    (session && !main) && !automated(engine)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn notice_kind(kind: &str) -> bool {
    (*kind == *(&"report_notice".to_owned())) || (*kind == *(&"wait_notice".to_owned()))
}

/// Notices have only the main route. Landing records stay in the workspace.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn selected_for(assigned: bool, main_answer: bool, returned_unread: bool, worker: bool, is_main: bool, any_ack: bool, kind: &str) -> bool {
    if notice_kind(kind) {
        is_main && !any_ack
    } else {
        (!(*kind == *(&"landing_review".to_owned())) && (main_answer || !worker)) && recipient_eligible(assigned, main_answer, returned_unread)
    }
}

/// Whether a pane overlord lists runs a registered session: its session is the registered
/// provider session.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn runs(provider: &str, session: &str) -> bool {
    *session == *provider
}

/// Whether overlord's word for a pane's state says its agent waits for a new message.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn is_idle(state: &str) -> bool {
    *state == *(&"idle".to_owned())
}

/// What overlord reports of a pane that runs the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pane {
    pub idle: bool,
    pub approximate: bool,
    pub asked: bool,
}

/// What the controller knows of a receiver; only `ready` permits a send.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Receiver {
    Unconfigured,
    Unanswered,
    Unmatched,
    Ambiguous,
    Approximate,
    Busy,
    Question,
    Occupied,
    Ready,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn receiver(configured: bool, answered: bool, flying: bool, panes: &[Pane]) -> Receiver {
    if !configured {
        Receiver::Unconfigured
    } else if !answered {
        Receiver::Unanswered
    } else {
        match &panes[..] {
            [] => Receiver::Unmatched,
            [pane, rest @ ..] => {
                if !rest.is_empty() {
                    Receiver::Ambiguous
                } else if pane.approximate {
                    Receiver::Approximate
                } else if pane.asked {
                    Receiver::Question
                } else if !pane.idle {
                    Receiver::Busy
                } else if flying {
                    Receiver::Occupied
                } else {
                    Receiver::Ready
                }
            }
        }
    }
}

/// Whether some host did not answer, from the answered flags of every host read.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn down(answered: &[bool]) -> bool {
    answered.iter().any(|&a| !a)
}

/// The receiver across hosts, from the facts read: whether some host is down, whether more
/// than one host holds the session, and the panes on the one holding host when there is one. The
/// controller gathers those facts; only answering hosts list panes, and with more than one holder
/// the panes are ignored. Ready only through a single holder's one certain idle free pane, with no
/// holder it reads uncertain while some host is down and unmatched once every host answered
/// without the session, and more than one holder reads ambiguous and nothing is sent.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn addressed(configured: bool, downed: bool, more_than_one: bool, panes: &[Pane], flying: bool) -> Receiver {
    if !configured {
        Receiver::Unconfigured
    } else if more_than_one {
        Receiver::Ambiguous
    } else {
        match &panes[..] {
            [] => {
                if downed {
                    Receiver::Unanswered
                } else {
                    Receiver::Unmatched
                }
            }
            [pane, rest @ ..] => {
                if !rest.is_empty() {
                    Receiver::Ambiguous
                } else {
                    receiver(true, true, flying, &vec![pane.to_owned()])
                }
            }
        }
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn receiver_label(x: Receiver) -> String {
    match x {
        Receiver::Unconfigured => "Not delivered: AC_OVERLORD is not set".to_owned(),
        Receiver::Unanswered => "Waiting: overlord did not answer".to_owned(),
        Receiver::Unmatched => "Waiting: the session id changed or its pane closed; register the session again".to_owned(),
        Receiver::Ambiguous => "Waiting: more than one pane runs the registered session".to_owned(),
        Receiver::Approximate => "Waiting: overlord is not certain which session the pane runs".to_owned(),
        Receiver::Busy => "Waiting: the receiver is not idle".to_owned(),
        Receiver::Question => "Waiting: the receiver has a question open".to_owned(),
        Receiver::Occupied => "Waiting: another delivery to this session is in flight".to_owned(),
        Receiver::Ready => "Waiting to deliver".to_owned(),
    }
}

/// What a person must do now for a receiver that cannot take input. A busy or occupied
/// receiver waits; a question is answered by the person holding it, so it asks for action.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn receiver_action(x: Receiver) -> String {
    match x {
        Receiver::Unconfigured => "Set AC_OVERLORD for the controller service and restart it".to_owned(),
        Receiver::Unanswered => "Check the Overlord service and network of the host named in the reason, or of the controller's own host when none is named".to_owned(),
        Receiver::Unmatched => "Register the session's current provider session or reopen it exactly".to_owned(),
        Receiver::Ambiguous => "Close every extra pane running this session".to_owned(),
        Receiver::Approximate => "Reopen this session exactly with the relieve skill (same thread, no shared writer, configured title), or read pending messages with ac workspace show and acknowledge each with ac workspace apply".to_owned(),
        Receiver::Busy => "Wait until the receiver is idle".to_owned(),
        Receiver::Question => "Answer or close the receiver's open question".to_owned(),
        Receiver::Occupied => "Wait for the in-flight delivery to be seen".to_owned(),
        Receiver::Ready => "No action needed".to_owned(),
    }
}

/// Whether the receiver state needs a person to act rather than ordinary waiting.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn receiver_needs_action(x: Receiver) -> bool {
    match x {
        Receiver::Unconfigured => true,
        Receiver::Unanswered => true,
        Receiver::Unmatched => true,
        Receiver::Ambiguous => true,
        Receiver::Approximate => true,
        Receiver::Question => true,
        Receiver::Busy => false,
        Receiver::Occupied => false,
        Receiver::Ready => false,
    }
}

/// Why the receiver refused a message that is still pending at the text it was offered.
/// `absent`: no current refusal. `inputBox`: overlord could not confirm the receiver's input box
/// clear (a draft, a menu, a confirmation, a prompt or an unrecognised row), so the advice is to
/// look rather than to submit. `unreachable`: the send could not reach the overlord whose pane
/// reading had just answered; a peer's reason names the peer, the controller's own host is unnamed.
/// `other`: any other refusal, or one recorded before its cause was kept; the shown reason names it.
/// A refusal that only raced a change (not idle, a question opened, the session guessed) is read
/// as that receiver state at the next observation, which carries the state's own action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    Absent,
    InputBox,
    Unreachable,
    Other,
}

/// How the controller classifies a send that overlord refused: an unreachable overlord is known
/// by the failed connection itself, and the input box only by overlord's own input-box reason.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn refusal_of(unreachable: bool, input_not_clear: bool) -> Refusal {
    if unreachable {
        Refusal::Unreachable
    } else if input_not_clear {
        Refusal::InputBox
    } else {
        Refusal::Other
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn refusal_action(x: Refusal) -> String {
    match x {
        Refusal::Absent => receiver_action(Receiver::Ready),
        Refusal::InputBox => "Look at the receiver's pane: overlord could not confirm its input box is clear, so a draft, menu, confirmation or prompt may hold it; resolve that there, or read the held messages with ac workspace show".to_owned(),
        Refusal::Unreachable => "Check the Overlord service and network of the host named in the reason, or of the controller's own host when none is named; or read the held messages with ac workspace show".to_owned(),
        Refusal::Other => "The receiver refused the held messages for the reason shown; if it persists they cannot be typed there, so read them with ac workspace show".to_owned(),
    }
}

/// A ready receiver still blocks delivery while it refused a message that is pending now: the
/// person acts on the refusal's own cause. A refusal of a message that is no longer pending, or that
/// was delivered since, is history (`absent`) and asks for nothing.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn receiver_blocked(r: Receiver, refusal: Refusal) -> bool {
    receiver_needs_action(r) || ((r == Receiver::Ready) && !(refusal == Refusal::Absent))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn receiver_action_for(r: Receiver, refusal: Refusal) -> String {
    if r == Receiver::Ready {
        refusal_action(refusal)
    } else {
        receiver_action(r)
    }
}

/// Whether overlord certainly names the one pane that runs the session; a conversation links to
/// its receiver's pane only then.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn receiver_certain(known: Receiver) -> bool {
    (((known == Receiver::Busy) || (known == Receiver::Question)) || (known == Receiver::Occupied)) || (known == Receiver::Ready)
}

/// Panes are observed for a page while its last request is this many seconds old; after that the
/// last observation is forgotten.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn watched(age: u64) -> bool {
    age < 10
}

/// An unseen attempt of this age in seconds still keeps its session to itself.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn in_flight(age: u64) -> bool {
    age < 30
}

/// Whether a session has an attempt in flight, from the ages of its unseen attempts.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn occupied(unseen: &[u64]) -> bool {
    !unseen.iter().all(|&age| !in_flight(age))
}

/// The seconds overlord has to answer a request to type.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn answer_limit() -> u64 {
    10
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn sendable(known: Receiver, owed: bool) -> bool {
    (known == Receiver::Ready) && owed
}

/// Unread commander input takes precedence over a reminder sharing its delivery fence.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn nudge_due(owed: bool, unread: bool, changed: bool, age: u64) -> bool {
    (owed && !unread) && (changed || (180 <= age))
}

/// An attempt counts as seen when a pane that certainly runs its session shows a request naming
/// it.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn seen(matched: bool, approximate: bool, named: bool) -> bool {
    (matched && !approximate) && named
}

/// What a receiver holds of a message is the number of the last amendment it was given with it,
/// zero for the original text, or nothing. It is owed the message while it holds nothing, and owed a
/// correction while it holds a text older than the latest.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn outstanding(held: Option<u64>, latest: u64) -> bool {
    !held.is_some_and(|x| (latest <= x))
}

/// An outstanding text is a correction when the receiver already holds an earlier text of the message;
/// a message amended before it was received leaves once, with its latest text.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn correction(held: Option<u64>, latest: u64) -> bool {
    held.is_some_and(|x| (x < latest))
}

/// What a receiver holds after it acknowledges by hand that it read the text numbered `read`:
/// that text, unless it already holds a later one. An acknowledgement names the text that was read,
/// so a receiver that read only an earlier text is still owed the correction.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn acknowledged(held: Option<u64>, read: u64) -> u64 {
    match held {
        Some(had) => {
            if had < read {
                read
            } else {
                had
            }
        }
        None => read,
    }
}

/// What a receiver holds once an attempt that gave it the text numbered `gave` was refused: what
/// it held before that attempt (`corrects`, nothing for a first text), but only while it still holds
/// the refused text, and never less than the highest text it acknowledged by hand (`read`). A text it
/// was given or acknowledged since, including the refused text itself, stays held.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn restored(held: Option<u64>, gave: u64, read: Option<u64>, corrects: Option<u64>) -> Option<u64> {
    match held {
        Some(had) => {
            if had == gave {
                match read {
                    Some(had_1) => Some(acknowledged(corrects, had_1)),
                    None => corrects,
                }
            } else {
                Some(had)
            }
        }
        None => None,
    }
}

/// The bytes of one typed text.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn limit() -> u64 {
    12288
}

/// The most messages one typed text holds.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn most() -> u64 {
    50
}

/// The bytes left for messages under a heading of that size.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn budget(heading: u64) -> u64 {
    limit().saturating_sub(heading)
}

/// A message this large cannot be typed even alone and is replaced by a line naming it.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn oversize(heading: u64, size: u64) -> bool {
    budget(heading) < size
}

/// How many of the oldest unread messages leave together, from their sizes as typed.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn batch(left: u64, room: u64, x: &[u64]) -> u64 {
    match &x[..] {
        [] => 0,
        [size, rest @ ..] => {
            if (0 < room) && ((*size) <= left) {
                batch(left.saturating_sub(*size), room.saturating_sub(1), rest).checked_add(1).expect("a number past a u64")
            } else {
                0
            }
        }
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn selected(heading: u64, sizes: &[u64]) -> u64 {
    batch(budget(heading), most(), sizes)
}

/// Input enters a running turn through its receiver's hook only when the commander wrote it and
/// the session's adapter reports a character limit; all other input is typed to a ready receiver.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn hooked(commander: bool, limited: bool) -> bool {
    commander && limited
}

/// Collect commander input across the pending threads of one session.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn pending_commander(held: bool, next_row: bool) -> bool {
    held || next_row
}

/// A hook moment carries input only when no subagent raised it.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn momentary(subagent: bool) -> bool {
    !subagent
}

/// A debt gate may block only while the advertised escape command is available.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn debt_gate(owed: bool, escape: bool) -> bool {
    owed && escape
}

/// Only a main whose adapter supports tool context tracks the last observed list.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn track_replies(main: bool, supported: bool) -> bool {
    main && supported
}

/// Remind once per changed, nonempty list without claiming input.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn reply_hint(owed: bool, changed: bool) -> bool {
    owed && changed
}

/// A claim, typed or by hook, is granted to the registered session with unread input and no
/// attempt in flight.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn granted(provider: &str, session: &str, unread: bool, flying: bool) -> bool {
    (runs(provider, session) && unread) && !flying
}

/// The bytes withheld from a text for a hook, whose adapter counts characters.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn reserve(characters: u64) -> u64 {
    limit().saturating_sub(characters)
}

/// What the page adds beside waiting input that a hook would carry (`owed`): the channel is off
/// without a marker, and unproven until the session's hook has claimed once.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn channel_note(owed: bool, marked: bool, proven: bool) -> String {
    if !owed || (marked && proven) {
        "".to_owned()
    } else {
        ["Mid-turn channel is off: ".to_owned(), (if marked {
            "this session's hook has not claimed yet".to_owned()
        } else {
            "the controller has no writable runtime directory".to_owned()
        })].concat()
    }
}

/// How a commander instruction stands for a returning main: valid, superseded by an
/// explicit link, or uncertain when ordering or coverage is unknown or a later commander
/// message exists without such a link. Nothing is guessed from text similarity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Standing {
    Valid,
    Superseded,
    Uncertain,
}

/// Only an explicit decline recorded against the current text invalidates it.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn invalidates(kind: &str, current: bool) -> bool {
    (*kind == *(&"declined".to_owned())) && current
}

/// `superseded` is an explicit invalidation of this text.
/// `later` is another commander message in the same conversation. Without the link the
/// earlier instruction is uncertain, not valid. An answered outcome responds without
/// invalidating.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn standing(ordered: bool, covered: bool, superseded: bool, later: bool) -> Standing {
    if !ordered || !covered {
        Standing::Uncertain
    } else if superseded {
        Standing::Superseded
    } else if later {
        Standing::Uncertain
    } else {
        Standing::Valid
    }
}

/// Only a valid instruction is delivered as current.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn delivered(s: Standing) -> bool {
    s == Standing::Valid
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub channel: String,
    pub kind: String,
    pub seen: u64,
    pub succeeded: bool,
    pub pending: Option<u64>,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Due {
    pub detail: String,
    pub since: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reminder {
    pub identity: String,
    pub since: Option<u64>,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn fault_line_seen(was: u64, now: u64) -> u64 {
    if was < now {
        was
    } else {
        now
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn fault_lines_after(known: &[Line], kind: &str, current: &[String], absent_succeeded: bool, now: u64) -> Vec<Line> {
    known.iter().flat_map(|line| (if !(*(&line.kind) == *kind) {
        vec![line.to_owned()]
    } else if fault_forgotten(line.succeeded || (!current.iter().any(|candidate_2| *candidate_2 == *(&line.detail)) && (absent_succeeded || current.is_empty())), now.saturating_sub(fault_line_seen(line.seen, now))) {
        vec![]
    } else if current.iter().any(|candidate_1| *candidate_1 == *(&line.detail)) {
        vec![Line { channel: line.channel.to_owned(), kind: line.kind.to_owned(), seen: now, succeeded: false, pending: line.pending, detail: line.detail.to_owned() }]
    } else {
        vec![Line { channel: line.channel.to_owned(), kind: line.kind.to_owned(), seen: fault_line_seen(line.seen, now), succeeded: line.succeeded || (!current.iter().any(|candidate| *candidate == *(&line.detail)) && (absent_succeeded || current.is_empty())), pending: line.pending, detail: line.detail.to_owned() }]
    })).collect::<Vec<_>>()
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn fault_observed(known: &[Line], channel: &str, kind: &str, details: &[String], tell: bool, now: u64) -> (Vec<Line>, Vec<Due>) {
    match &details[..] {
        [] => (known.to_owned(), vec![]),
        [detail, rest @ ..] => {
            if !tell {
                (known.to_owned(), vec![])
            } else {
                match (&known.iter().find(|&line| (((*(&line.channel) == *channel) && (*(&line.kind) == *kind)) && (*(&line.detail) == *detail))).cloned()) {
                    Some(line_1) => {
                        match line_1.pending {
                            Some(since) => {
                                match (&fault_observed(known, channel, kind, rest, tell, now)) {
                                    (lines, dues) => (lines.to_owned(), [vec![Due { detail: detail.to_owned(), since }], dues.to_owned()].concat()),
                                }
                            }
                            None => fault_observed(known, channel, kind, rest, tell, now),
                        }
                    }
                    None => {
                        match (&fault_observed(&[known.to_owned(), vec![Line { channel: channel.to_owned(), kind: kind.to_owned(), seen: now, succeeded: false, pending: Some(now), detail: detail.to_owned() }]].concat(), channel, kind, rest, tell, now)) {
                            (lines_1, dues_1) => (lines_1.to_owned(), [vec![Due { detail: detail.to_owned(), since: now }], dues_1.to_owned()].concat()),
                        }
                    }
                }
            }
        }
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn fault_acknowledged(known: &[Line], channel: &str, kind: &str, detail: &str, since: u64) -> Vec<Line> {
    known.iter().map(|line| (if ((*(&line.channel) == *channel) && (*(&line.kind) == *kind)) && (*(&line.detail) == *detail) {
        match line.pending {
            Some(since_1) => {
                if since_1 == since {
                    Line { channel: line.channel.to_owned(), kind: line.kind.to_owned(), seen: line.seen, succeeded: line.succeeded, pending: None, detail: line.detail.to_owned() }
                } else {
                    line.to_owned()
                }
            }
            None => line.to_owned(),
        }
    } else {
        line.to_owned()
    })).collect::<Vec<_>>()
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn reminder_observed(held: &Reminder, identity: &str, owed: bool, fresh: u64) -> Reminder {
    if !owed {
        Reminder { identity: identity.to_owned(), since: None }
    } else if *(&held.identity) == *identity {
        held.to_owned()
    } else {
        Reminder { identity: identity.to_owned(), since: Some(fresh) }
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::match_single_binding, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn reminder_acknowledged(held: &Reminder, identity: &str, since: u64) -> Reminder {
    match held.since {
        Some(since_1) => {
            if (*(&held.identity) == *identity) && (since_1 == since) {
                Reminder { identity: held.identity.to_owned(), since: None }
            } else {
                held.to_owned()
            }
        }
        None => held.to_owned(),
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for PushOutcome {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Delivered" => Self::Delivered,
            "Retry" => Self::Retry,
            "Rejected" => Self::Rejected,
            "Uncertain" => Self::Uncertain,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Delivered => serde_json::json!(["Delivered"]),
            Self::Retry => serde_json::json!(["Retry"]),
            Self::Rejected => serde_json::json!(["Rejected"]),
            Self::Uncertain => serde_json::json!(["Uncertain"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Pane {
    fn read(value: &serde_json::Value) -> Self {
        Self { idle: crate::test_lean::Case::read(&value[0]), approximate: crate::test_lean::Case::read(&value[1]), asked: crate::test_lean::Case::read(&value[2]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.idle), crate::test_lean::Case::show(&self.approximate), crate::test_lean::Case::show(&self.asked)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Receiver {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Unconfigured" => Self::Unconfigured,
            "Unanswered" => Self::Unanswered,
            "Unmatched" => Self::Unmatched,
            "Ambiguous" => Self::Ambiguous,
            "Approximate" => Self::Approximate,
            "Busy" => Self::Busy,
            "Question" => Self::Question,
            "Occupied" => Self::Occupied,
            "Ready" => Self::Ready,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Unconfigured => serde_json::json!(["Unconfigured"]),
            Self::Unanswered => serde_json::json!(["Unanswered"]),
            Self::Unmatched => serde_json::json!(["Unmatched"]),
            Self::Ambiguous => serde_json::json!(["Ambiguous"]),
            Self::Approximate => serde_json::json!(["Approximate"]),
            Self::Busy => serde_json::json!(["Busy"]),
            Self::Question => serde_json::json!(["Question"]),
            Self::Occupied => serde_json::json!(["Occupied"]),
            Self::Ready => serde_json::json!(["Ready"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Refusal {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Absent" => Self::Absent,
            "InputBox" => Self::InputBox,
            "Unreachable" => Self::Unreachable,
            "Other" => Self::Other,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Absent => serde_json::json!(["Absent"]),
            Self::InputBox => serde_json::json!(["InputBox"]),
            Self::Unreachable => serde_json::json!(["Unreachable"]),
            Self::Other => serde_json::json!(["Other"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Standing {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Valid" => Self::Valid,
            "Superseded" => Self::Superseded,
            "Uncertain" => Self::Uncertain,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Valid => serde_json::json!(["Valid"]),
            Self::Superseded => serde_json::json!(["Superseded"]),
            Self::Uncertain => serde_json::json!(["Uncertain"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Line {
    fn read(value: &serde_json::Value) -> Self {
        Self { channel: crate::test_lean::Case::read(&value[0]), kind: crate::test_lean::Case::read(&value[1]), seen: crate::test_lean::Case::read(&value[2]), succeeded: crate::test_lean::Case::read(&value[3]), pending: crate::test_lean::Case::read(&value[4]), detail: crate::test_lean::Case::read(&value[5]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.channel), crate::test_lean::Case::show(&self.kind), crate::test_lean::Case::show(&self.seen), crate::test_lean::Case::show(&self.succeeded), crate::test_lean::Case::show(&self.pending), crate::test_lean::Case::show(&self.detail)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Due {
    fn read(value: &serde_json::Value) -> Self {
        Self { detail: crate::test_lean::Case::read(&value[0]), since: crate::test_lean::Case::read(&value[1]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.detail), crate::test_lean::Case::show(&self.since)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Reminder {
    fn read(value: &serde_json::Value) -> Self {
        Self { identity: crate::test_lean::Case::read(&value[0]), since: crate::test_lean::Case::read(&value[1]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.identity), crate::test_lean::Case::show(&self.since)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "push_status" => push_status(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "push_receipt" => push_receipt(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "needs_read_receipt" => needs_read_receipt(&<String>::read(&args[0]), &<String>::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4])).show(),
        "due" => due(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "automated" => automated(&<String>::read(&args[0])).show(),
        "recipient_eligible" => recipient_eligible(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "hook_retry" => hook_retry(&<String>::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "fault_forgotten" => fault_forgotten(Case::read(&args[0]), Case::read(&args[1])).show(),
        "not_own" => not_own(&<String>::read(&args[0]), &<String>::read(&args[1])).show(),
        "same_route" => same_route(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "prior_evidence" => prior_evidence(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5]), Case::read(&args[6])).show(),
        "as_main" => as_main(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4])).show(),
        "main_route" => main_route(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "received" => received(Case::read(&args[0]), &<String>::read(&args[1])).show(),
        "incoming" => incoming(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "awaited" => awaited(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "retire_notice" => retire_notice(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5])).show(),
        "responder" => responder(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "worker_authored" => worker_authored(Case::read(&args[0]), Case::read(&args[1]), &<String>::read(&args[2])).show(),
        "notice_kind" => notice_kind(&<String>::read(&args[0])).show(),
        "selected_for" => selected_for(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5]), &<String>::read(&args[6])).show(),
        "runs" => runs(&<String>::read(&args[0]), &<String>::read(&args[1])).show(),
        "is_idle" => is_idle(&<String>::read(&args[0])).show(),
        "receiver" => receiver(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), &<Vec<Pane>>::read(&args[3])).show(),
        "down" => down(&<Vec<bool>>::read(&args[0])).show(),
        "addressed" => addressed(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), &<Vec<Pane>>::read(&args[3]), Case::read(&args[4])).show(),
        "receiver_label" => receiver_label(Case::read(&args[0])).show(),
        "receiver_action" => receiver_action(Case::read(&args[0])).show(),
        "receiver_needs_action" => receiver_needs_action(Case::read(&args[0])).show(),
        "refusal_of" => refusal_of(Case::read(&args[0]), Case::read(&args[1])).show(),
        "refusal_action" => refusal_action(Case::read(&args[0])).show(),
        "receiver_blocked" => receiver_blocked(Case::read(&args[0]), Case::read(&args[1])).show(),
        "receiver_action_for" => receiver_action_for(Case::read(&args[0]), Case::read(&args[1])).show(),
        "receiver_certain" => receiver_certain(Case::read(&args[0])).show(),
        "watched" => watched(Case::read(&args[0])).show(),
        "in_flight" => in_flight(Case::read(&args[0])).show(),
        "occupied" => occupied(&<Vec<u64>>::read(&args[0])).show(),
        "answer_limit" => answer_limit().show(),
        "sendable" => sendable(Case::read(&args[0]), Case::read(&args[1])).show(),
        "nudge_due" => nudge_due(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "seen" => seen(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "outstanding" => outstanding(Case::read(&args[0]), Case::read(&args[1])).show(),
        "correction" => correction(Case::read(&args[0]), Case::read(&args[1])).show(),
        "acknowledged" => acknowledged(Case::read(&args[0]), Case::read(&args[1])).show(),
        "restored" => restored(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "limit" => limit().show(),
        "most" => most().show(),
        "budget" => budget(Case::read(&args[0])).show(),
        "oversize" => oversize(Case::read(&args[0]), Case::read(&args[1])).show(),
        "batch" => batch(Case::read(&args[0]), Case::read(&args[1]), &<Vec<u64>>::read(&args[2])).show(),
        "selected" => selected(Case::read(&args[0]), &<Vec<u64>>::read(&args[1])).show(),
        "hooked" => hooked(Case::read(&args[0]), Case::read(&args[1])).show(),
        "pending_commander" => pending_commander(Case::read(&args[0]), Case::read(&args[1])).show(),
        "momentary" => momentary(Case::read(&args[0])).show(),
        "debt_gate" => debt_gate(Case::read(&args[0]), Case::read(&args[1])).show(),
        "track_replies" => track_replies(Case::read(&args[0]), Case::read(&args[1])).show(),
        "reply_hint" => reply_hint(Case::read(&args[0]), Case::read(&args[1])).show(),
        "granted" => granted(&<String>::read(&args[0]), &<String>::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "reserve" => reserve(Case::read(&args[0])).show(),
        "channel_note" => channel_note(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "invalidates" => invalidates(&<String>::read(&args[0]), Case::read(&args[1])).show(),
        "standing" => standing(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "delivered" => delivered(Case::read(&args[0])).show(),
        "fault_line_seen" => fault_line_seen(Case::read(&args[0]), Case::read(&args[1])).show(),
        "fault_lines_after" => fault_lines_after(&<Vec<Line>>::read(&args[0]), &<String>::read(&args[1]), &<Vec<String>>::read(&args[2]), Case::read(&args[3]), Case::read(&args[4])).show(),
        "fault_observed" => fault_observed(&<Vec<Line>>::read(&args[0]), &<String>::read(&args[1]), &<String>::read(&args[2]), &<Vec<String>>::read(&args[3]), Case::read(&args[4]), Case::read(&args[5])).show(),
        "fault_acknowledged" => fault_acknowledged(&<Vec<Line>>::read(&args[0]), &<String>::read(&args[1]), &<String>::read(&args[2]), &<String>::read(&args[3]), Case::read(&args[4])).show(),
        "reminder_observed" => reminder_observed(&<Reminder>::read(&args[0]), &<String>::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "reminder_acknowledged" => reminder_acknowledged(&<Reminder>::read(&args[0]), &<String>::read(&args[1]), Case::read(&args[2])).show(),
        _ => return None,
    })
}
