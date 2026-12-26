use super::*;
use crate::workspace::{brief::Brief, types::Wip};

fn goal(mission: &str, closed: bool, work: Vec<super::super::GoalWork>) -> Goal {
    Goal {
        area: None,
        mission: mission.to_owned(),
        repository: "ac".to_owned(),
        title: "Goal".to_owned(),
        closed,
        outcome: None,
        awaiting_outcome: false,
        work_key: String::new(),
        met: 0,
        dropped: 0,
        untouched: false,
        work,
        pulse: super::super::Pulse {
            pending_answers: vec![],
            met: 0,
            total: 0,
            last: None,
            latest_known: true,
            turns: vec![],
            more: 0,
        },
    }
}

fn work(task: &str, phase: Phase, why: Option<&str>) -> super::super::GoalWork {
    super::super::GoalWork {
        task: task.to_owned(),
        repository: "ac".to_owned(),
        title: task.to_owned(),
        judge: "judge-a".to_owned(),
        phase,
        label: String::new(),
        standing: String::new(),
        queued: false,
        held: false,
        undecided: false,
        conditions: vec![],
        accepted: None,
        since: Some("2026-12-19T00:00:00Z".to_owned()),
        dated_by: None,
        stopped: None,
        asked: None,
        why: why.map(str::to_owned),
        start: None,
        resumes_by: None,
        resumer: None,
        holder: (phase == Phase::Reported).then(|| super::super::Holder {
            who: Some("judge-a".to_owned()),
            ..Default::default()
        }),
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

#[test]
fn every_open_task_is_counted_once_and_a_recorded_reason_is_not_ready() {
    let every = "backoff until 2100-01-01 00:00:00 UTC · every task after: no CLI";
    let mut undecided = work("undecided", Phase::Ready, None);
    undecided.undecided = true;
    let mut held = work("held", Phase::Ready, None);
    held.start = Some(super::super::StartHold {
        kind: "slot",
        ..super::super::StartHold::unread("busy")
    });
    let mut unread = work("unread", Phase::Ready, None);
    unread.start = Some(super::super::StartHold::unread("busy"));
    let no_record = "Unknown · the record of start attempts cannot be read";
    let mut kept = work("kept", Phase::Ready, None);
    kept.held = true;
    let mut queued = work("queued", Phase::Reported, None);
    queued.queued = true;
    let mut held_report = work("held-report", Phase::Reported, None);
    held_report.held = true;
    let mut failed = work("failed", Phase::Reported, None);
    failed.standing = "Gate failed · not queued · verify again · test failed".into();
    let mut blocked = work("blocked", Phase::Reported, None);
    blocked.standing = "Queue blocked · could not resolve commit".into();
    let every_state = vec![
        undecided,
        held,
        kept,
        work("paused", Phase::Ready, Some(every)),
        work("stopped", Phase::Ready, Some("restart limit reached")),
        work("ready", Phase::Ready, None),
        queued,
        held_report,
        unread,
        work("no-record", Phase::Ready, Some(no_record)),
        work("silent", Phase::Running, Some("Unknown · no answer")),
        failed,
        blocked,
    ];
    let goals = [
        goal("settled", true, vec![]),
        goal("goal", false, every_state),
    ];
    let boards = Boards {
        list: vec![],
        no_area: super::super::NoArea {
            goals: 0,
            threads: 0,
        },
    };
    let reviewers = ["failed", "blocked", "queued", "held-report"]
        .map(|task| (task.to_owned(), "judge-a".to_owned()))
        .into();
    let main = Some("main");
    let view = home(
        &goals,
        &[],
        &[],
        &[],
        &boards,
        main,
        &context_wip(),
        &reviewers,
    );
    let [row] = view.goals.as_slice() else {
        panic!("a settled closed goal stays on the home");
    };
    assert_eq!(row.mission, "goal");
    let counts = (row.open, row.undecided, row.held, row.ready, row.working);
    assert_eq!(counts, (13, 1, 3, 3, 1));
    let states: Vec<_> = view
        .blocked
        .iter()
        .map(|b| (b.task.as_str(), b.state, b.holder.who.as_deref()))
        .collect();
    let expected = [
        ("held", "on_hold", None),
        ("kept", "on_hold", None),
        ("paused", "stopped", None),
        ("stopped", "stopped", None),
        ("queued", "queued", Some("judge-a")),
        ("held-report", "on_hold", Some("judge-a")),
        ("unread", "unread", None),
        ("no-record", "unread", None),
        ("silent", "unknown", None),
        ("failed", "verify_failed", Some("judge-a")),
        ("blocked", "queue_blocked", Some("judge-a")),
    ];
    assert_eq!(states, expected);
    for (at, reason) in [(9, "test failed"), (10, "could not resolve commit")] {
        assert!(view.blocked[at].reason.ends_with(reason));
    }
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
    let mut wip = context_wip();
    wip.full = true;
    wip.open_goals = 5;
    wip.max_open_goals = 5;
    let view = home(
        &[],
        &[],
        &[],
        &conditions,
        &boards,
        None,
        &wip,
        &Default::default(),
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
}

#[test]
fn main_receiver_stall_passes_reason_action_and_pending_when_attention_is_needed() {
    let mut brief = context_brief();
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

#[test]
fn a_cut_reason_is_marked_as_cut() {
    assert_eq!(shortened("Whole reason"), "Whole reason");
    let cut = shortened(&"가".repeat(181));
    assert_eq!((cut.chars().count(), cut.ends_with('…')), (181, true));
    assert_eq!(shortened(&"가".repeat(180)), "가".repeat(180));
}
