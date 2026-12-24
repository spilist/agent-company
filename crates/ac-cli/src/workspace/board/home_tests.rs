use super::*;
use crate::workspace::{brief::Brief, types::Wip};

fn pulse(last: Option<super::super::PulseResult>) -> super::super::Pulse {
    super::super::Pulse {
        pending_answers: vec![],
        met: u64::from(last.is_some()),
        total: u64::from(last.is_some()),
        last,
        latest_known: true,
        turns: vec![],
        more: 0,
    }
}

fn accepted(mission: &str, title: &str, closed: bool, result_title: &str, at: &str) -> Goal {
    Goal {
        area: None,
        mission: mission.to_owned(),
        repository: "ac".to_owned(),
        title: title.to_owned(),
        closed,
        outcome: None,
        awaiting_outcome: false,
        work_key: String::new(),
        met: 1,
        dropped: 0,
        untouched: false,
        work: vec![],
        pulse: pulse(Some(super::super::PulseResult {
            task: format!("task-{mission}"),
            title: result_title.to_owned(),
            thread: Some(format!("thread-{mission}")),
            at: Some(at.to_owned()),
            by: Some("worker".to_owned()),
        })),
    }
}

fn work(
    task: &str,
    title: &str,
    judge: &str,
    phase: Phase,
    held: bool,
    queued: bool,
) -> super::super::GoalWork {
    super::super::GoalWork {
        task: task.to_owned(),
        repository: "ac".to_owned(),
        title: title.to_owned(),
        judge: judge.to_owned(),
        phase,
        label: String::new(),
        standing: String::new(),
        queued,
        held,
        undecided: false,
        conditions: vec![],
        accepted: None,
        since: Some("2026-12-19T00:00:00Z".to_owned()),
        why: None,
        start: None,
        resumes_by: None,
        resumer: None,
    }
}

fn context_brief() -> Brief {
    Brief {
        possible_answers: vec![],
        main_session: Some("main".into()),
        instructions: vec![],
        superseded_texts: vec![],
        open_work: vec![],
        open_promises: vec![],
        waiting_delivery: vec![],
        waiting_tasks: vec![],
        officer: None,
        main_receiver: None,
    }
}

fn context_wip() -> Wip {
    Wip {
        max_open_goals: 5,
        open_goals: 1,
        full: false,
    }
}

fn context() -> (Boards, Brief, Wip) {
    let boards = Boards {
        list: vec![],
        no_area: super::super::NoArea {
            goals: 0,
            threads: 0,
        },
    };
    (boards, context_brief(), context_wip())
}

#[test]
fn a_settled_closed_goal_leaves_the_home() {
    let goals = vec![
        accepted(
            "closed-goal",
            "Closed goal",
            true,
            "Closed goal accepted result",
            "2026-12-19T01:00:00Z",
        ),
        accepted(
            "open-goal",
            "Open goal",
            false,
            "Older open accepted result",
            "2026-12-18T20:00:00Z",
        ),
    ];
    let (boards, brief, wip) = context();
    let view = home(
        &goals,
        &[],
        &[],
        &[],
        &boards,
        brief.main_session.as_deref(),
        &wip,
        None,
        &reviewers(),
    );
    assert_eq!(view.goals.len(), 1);
    assert_eq!(view.goals[0].mission, "open-goal");
}

#[test]
fn gate_failed_and_queue_blocked_reports_show_reason_on_home() {
    let mut failed = work(
        "failed",
        "Failed report",
        "judge-a",
        Phase::Reported,
        false,
        false,
    );
    failed.standing = "Gate failed · not queued · verify again · test failed".into();
    let mut blocked = work(
        "blocked",
        "Blocked report",
        "judge-a",
        Phase::Reported,
        false,
        false,
    );
    blocked.standing = "Queue blocked · could not resolve commit".into();
    let goal = Goal {
        area: None,
        mission: "goal".into(),
        repository: "ac".into(),
        title: "Goal".into(),
        closed: false,
        outcome: None,
        awaiting_outcome: false,
        work_key: String::new(),
        met: 0,
        dropped: 0,
        untouched: false,
        work: vec![failed, blocked],
        pulse: pulse(None),
    };
    let (boards, brief, wip) = context();
    let view = home(
        &[goal],
        &[],
        &[],
        &[],
        &boards,
        brief.main_session.as_deref(),
        &wip,
        None,
        &reviewers(),
    );
    let failed = view
        .blocked
        .iter()
        .find(|row| row.task == "failed")
        .unwrap();
    assert_eq!(failed.state, "verify_failed");
    assert!(failed.reason.contains("Gate failed"));
    let blocked = view
        .blocked
        .iter()
        .find(|row| row.task == "blocked")
        .unwrap();
    assert_eq!(blocked.state, "queue_blocked");
    assert!(blocked.reason.contains("Queue blocked"));
}

#[test]
fn blocked_rows_beyond_pulse_turns_still_name_the_holder_from_their_record() {
    let goal = Goal {
        area: None,
        mission: "goal".into(),
        repository: "ac".into(),
        title: "Goal".into(),
        closed: false,
        outcome: None,
        awaiting_outcome: false,
        work_key: String::new(),
        met: 0,
        dropped: 0,
        untouched: false,
        work: vec![
            work(
                "queued",
                "Queued report",
                "judge-a",
                Phase::Reported,
                false,
                true,
            ),
            work(
                "held-report",
                "Held report",
                "judge-a",
                Phase::Reported,
                true,
                false,
            ),
            work(
                "held-ready",
                "Held ready work",
                "judge-a",
                Phase::Ready,
                true,
                false,
            ),
        ],
        pulse: pulse(None),
    };
    let (boards, brief, wip) = context();
    let view = home(
        &[goal],
        &[],
        &[],
        &[],
        &boards,
        brief.main_session.as_deref(),
        &wip,
        None,
        &reviewers(),
    );
    let row = |task: &str| view.blocked.iter().find(|row| row.task == task).unwrap();
    assert_eq!(row("queued").state, "queued");
    assert_eq!(row("queued").who.as_deref(), Some("judge-a"));
    assert_eq!(row("held-report").state, "on_hold");
    assert_eq!(row("held-report").who.as_deref(), Some("judge-a"));
    assert_eq!(row("held-ready").state, "on_hold");
    assert_eq!(row("held-ready").who, None);
}

#[test]
fn every_open_task_is_counted_once_and_a_shared_backoff_is_not_a_stop() {
    let every = "backoff until 2100-01-01 00:00:00 UTC · every task after: no CLI";
    let named = |task: &str, phase, why: Option<&str>| {
        let mut row = work(task, task, "judge-a", phase, false, false);
        row.why = why.map(str::to_owned);
        row
    };
    let mut undecided = named("undecided", Phase::Ready, None);
    undecided.undecided = true;
    let mut held = named("held", Phase::Ready, None);
    held.start = Some(super::super::StartHold::unread("busy"));
    let mut goal = accepted("goal", "Goal", false, "Result", "2026-12-19T01:00:00Z");
    goal.work = vec![
        undecided,
        held,
        named("paused", Phase::Ready, Some(every)),
        named("stopped", Phase::Ready, Some("restart limit reached")),
        named("ready", Phase::Ready, None),
    ];
    let (boards, brief, wip) = context();
    let main = brief.main_session.as_deref();
    let view = home(
        &[goal],
        &[],
        &[],
        &[],
        &boards,
        main,
        &wip,
        None,
        &reviewers(),
    );
    let row = &view.goals[0];
    let counts = (row.open, row.undecided, row.held, row.ready);
    assert_eq!(counts, (5, 1, 1, 2));
    let states: Vec<_> = view
        .blocked
        .iter()
        .map(|b| (b.task.as_str(), b.state))
        .collect();
    let expected = [
        ("held", "on_hold"),
        ("paused", "paused"),
        ("stopped", "stopped"),
    ];
    assert_eq!(states, expected);
}

#[test]
fn stalled_facts_come_from_brief_wip_conditions_and_boards() {
    let condition = |subject: &str, level| Condition {
        session: "watch".into(),
        subject: subject.into(),
        level,
        reported: level,
        stale: false,
        summary: String::new(),
        since: "2026-12-19T00:00:00Z".into(),
        observed_at: "2026-12-19T00:00:00Z".into(),
        report_sequence: None,
        valid_seconds: 600,
        occurrence: None,
    };
    let conditions = vec![
        condition("deployment", Level::Attention),
        condition("runner", Level::Unknown),
        condition("disk", Level::Ok),
    ];
    let boards = Boards {
        list: vec![super::super::Whiteboard {
            key: "area:ac:company".into(),
            kind: "area",
            repository: Some("ac".into()),
            title: "중대".into(),
            threads: vec![],
            goals: vec![],
            readings: vec!["deployment".into(), "runner".into()],
        }],
        no_area: super::super::NoArea {
            goals: 0,
            threads: 0,
        },
    };
    let mut brief = context_brief();
    brief.main_session = None;
    let mut wip = context_wip();
    wip.full = true;
    wip.open_goals = 5;
    wip.max_open_goals = 5;
    let installed = crate::workspace::perf::Installed {
        rev: "abcdef0123456789".into(),
        confirmed: true,
    };
    let view = home(
        &[],
        &[],
        &[],
        &conditions,
        &boards,
        brief.main_session.as_deref(),
        &wip,
        Some(&installed),
        &reviewers(),
    );
    assert!(view.stalled.main_missing);
    assert!(view.stalled.wip_full);
    assert_eq!((view.stalled.wip_open, view.stalled.wip_limit), (5, 5));
    assert_eq!(view.stalled.conditions_attention, 1);
    assert_eq!(view.stalled.conditions_unknown, 1);
    assert_eq!(
        view.stalled.conditions_board.as_deref(),
        Some("area:ac:company")
    );
    let installed = view.installed.expect("installed build");
    assert_eq!(installed.rev, "abcdef0123456789");
    assert!(installed.confirmed);
}

#[test]
fn main_receiver_stall_passes_reason_action_and_pending_when_attention_is_needed() {
    let (_, mut brief, _) = context();
    brief.main_receiver = Some(crate::workspace::brief::MainReceiver {
        session: "main".into(),
        receiver: crate::workspace::delivery::generated::Receiver::Approximate,
        label: "Waiting: overlord is not certain which session the pane runs".into(),
        detail: "".into(),
        action: "Reopen this session exactly".into(),
        blocked: true,
        observed_at: "2026-12-19T00:00:00Z".into(),
    });
    brief.waiting_delivery = vec![serde_json::json!({"thread":"t","session":"main","count":2})];
    let stalled = stuck(&brief).expect("main receiver stall");
    assert_eq!(
        stalled.receiver,
        crate::workspace::delivery::generated::Receiver::Approximate
    );
    assert_eq!(stalled.pending, 2);
    assert_eq!(
        stalled.label,
        "Waiting: overlord is not certain which session the pane runs"
    );
    assert_eq!(stalled.action, "Reopen this session exactly");
    brief.waiting_delivery.clear();
    assert!(stuck(&brief).is_none());
    brief.waiting_delivery = vec![serde_json::json!({"thread":"t","session":"main","count":2})];
    let waiting = brief.main_receiver.as_mut().unwrap();
    waiting.receiver = crate::workspace::delivery::generated::Receiver::Busy;
    waiting.blocked = false;
    assert!(stuck(&brief).is_none());
}

fn reviewers() -> std::collections::HashMap<String, String> {
    ["failed", "blocked", "queued", "held-report"]
        .map(|task| (task.to_owned(), "judge-a".to_owned()))
        .into()
}

#[test]
fn a_cut_reason_is_marked_as_cut() {
    assert_eq!(shortened("Whole reason"), "Whole reason");
    let cut = shortened(&"가".repeat(181));
    assert_eq!((cut.chars().count(), cut.ends_with('…')), (181, true));
    assert_eq!(shortened(&"가".repeat(180)), "가".repeat(180));
}
