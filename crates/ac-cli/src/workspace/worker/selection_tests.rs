use super::*;
use crate::workspace::board::{GoalCondition, generated::Square};
use crate::workspace::worker::next;
use std::path::Path;

const OLD: &str = "2026-06-01T00:00:00Z";
const NEW: &str = "2026-07-01T00:00:00Z";

fn task(id: &str, title: &str, at: &str) -> Task {
    serde_json::from_value(json!({
        "id": id, "mission": "m1", "repository": "ac",
        "state": {"phase": "ready", "revision": 1, "generation": 1},
        "current_sortie": null, "latest_report": null,
        "revisions": [{"revision": 1, "mission_revision": 1, "title": title, "requirements": title,
            "consumer": "main", "authority": "a", "reason": "r", "actor": "main", "recorded_at": at}],
        "sorties": [], "reports": [], "assessments": []
    }))
    .unwrap()
}

fn reported(mut task: Task, at: &str) -> Task {
    task.latest_report = Some(format!("r-{}", task.id));
    task.reports = serde_json::from_value(json!([{"id": format!("r-{}", task.id), "sortie": "s",
        "basis": {"mission_revision": 1, "revision": 1, "generation": 1}, "actor": "w",
        "outcome": "delivered", "summary": "s", "resume_when": null, "evidence": [], "recorded_at": at}]))
    .unwrap();
    task
}

pub(in crate::workspace::worker) fn work(task: &str) -> GoalWork {
    GoalWork {
        task: task.into(),
        repository: "ac".into(),
        title: task.into(),
        judge: "main".into(),
        phase: Phase::Ready,
        label: "".into(),
        standing: "".into(),
        queued: false,
        held: false,
        undecided: false,
        conditions: vec![GoalCondition {
            text: "one".into(),
            square: Square::Unmet,
        }],
        accepted: None,
        since: None,
        why: None,
        start: None,
        resumes_by: None,
        resumer: None,
    }
}

fn goal(tasks: &[&str]) -> Goal {
    Goal {
        area: None,
        mission: "m1".into(),
        repository: "ac".into(),
        title: "goal".into(),
        closed: false,
        outcome: None,
        awaiting_outcome: false,
        work_key: String::new(),
        met: 0,
        dropped: 0,
        untouched: false,
        work: tasks.iter().map(|t| work(t)).collect(),
        pulse: Default::default(),
    }
}

fn thread(task: &str, session: Option<&str>, role: Option<&str>) -> Thread<()> {
    Thread {
        id: task.into(),
        target: Target::Task { id: task.into() },
        revision: 1,
        generation: 1,
        session: session.map(str::to_owned),
        route_role: role.map(str::to_owned),
        hold_seconds: 0,
        context: (),
    }
}

fn session(id: &str) -> Session {
    Session {
        id: id.into(),
        engine: "claude".into(),
        provider_session: id.into(),
        label: id.into(),
        registered_at: OLD.into(),
    }
}

fn journal(tasks: Vec<Task>) -> Journal {
    Journal {
        schema: "ac.journal.v1",
        store: "store".into(),
        observed_at: NEW.into(),
        missions: vec![],
        tasks,
        outcomes: vec![],
        entries: vec![],
    }
}

struct Board {
    journal: Journal,
    goals: Vec<Goal>,
    threads: Vec<Thread<()>>,
    sessions: Vec<Session>,
    commander: HashMap<String, String>,
    landing: u64,
}

impl Board {
    fn new(tasks: Vec<Task>, goals: Vec<Goal>) -> Self {
        let threads = tasks.iter().map(|t| thread(&t.id, None, None)).collect();
        Board {
            journal: journal(tasks),
            goals,
            threads,
            sessions: vec![session("main"), session("cron"), session("peer")],
            commander: HashMap::new(),
            landing: 0,
        }
    }

    fn rows(&self, taker: Taker) -> Vec<Value> {
        rows(&Facts {
            journal: &self.journal,
            goals: &self.goals,
            threads: &self.threads,
            questions: &[],
            sessions: &self.sessions,
            main: Some("main"),
            landing: self.landing,
            commander: &self.commander,
            taker,
        })
    }
}

fn row<'a>(rows: &'a [Value], task: &str) -> &'a Value {
    rows.iter().find(|r| r["task"] == task).unwrap()
}

fn codes(rows: &[Value], task: &str) -> Vec<String> {
    row(rows, task)["blocked"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["code"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn commander_then_recovery_then_goal_then_other_and_prose_never_decides() {
    let board = Board::new(
        vec![
            task("a-screen", "Screen board ui web page", OLD),
            task("b-loose", "No goal", OLD),
            reported(task("c-repair", "no screen change", NEW), NEW),
            task("d-asked", "plain", NEW),
            task("e-older", "plain", OLD),
        ],
        vec![goal(&["a-screen", "c-repair", "d-asked", "e-older"])],
    );
    let mut board = board;
    board.goals[0].work.retain(|w| w.task != "b-loose");
    board.journal.tasks[1].mission = "m2".into();
    board
        .commander
        .insert("d-asked".into(), "2026-08-01T00:00:00Z".into());
    let rows = board.rows(Taker::Member);
    let order: Vec<_> = candidates(&rows);
    assert_eq!(order, ["d-asked", "c-repair", "a-screen", "e-older"]);
    assert_eq!(row(&rows, "d-asked")["ground"], "commander");
    assert_eq!(row(&rows, "c-repair")["ground"], "recovery");
    assert_eq!(row(&rows, "a-screen")["ground"], "goal");
    assert_eq!(codes(&rows, "b-loose"), ["goal_missing"]);
    assert_eq!(row(&rows, "a-screen")["since"], OLD);
}

#[test]
fn a_commander_comment_before_the_latest_report_is_already_answered() {
    let mut board = Board::new(vec![reported(task("t", "x", OLD), NEW)], vec![goal(&["t"])]);
    board.commander.insert("t".into(), OLD.into());
    assert_eq!(board.rows(Taker::Member)[0]["ground"], "recovery");
    board.commander.insert("t".into(), NEW.into());
    assert_eq!(board.rows(Taker::Member)[0]["ground"], "recovery");
    board
        .commander
        .insert("t".into(), "2026-08-01T00:00:00Z".into());
    assert_eq!(board.rows(Taker::Member)[0]["ground"], "commander");
}

#[test]
fn an_assignment_that_keeps_the_text_does_not_answer_the_commander() {
    let mut asked = task("t", "x", OLD);
    let mut again = asked.requirements().clone();
    again.revision = 2;
    again.recorded_at = "2026-08-01T00:00:00Z".into();
    asked.revisions.push(again);
    let mut board = Board::new(vec![asked], vec![goal(&["t"])]);
    board.commander.insert("t".into(), NEW.into());
    assert_eq!(board.rows(Taker::Member)[0]["ground"], "commander");
    board.journal.tasks[0].revisions[1].requirements = "y".into();
    assert_eq!(board.rows(Taker::Member)[0]["ground"], "goal");
}

#[test]
fn a_full_landing_queue_offers_new_ac_work_last() {
    let mut board = Board::new(
        vec![
            reported(task("repair", "x", OLD), OLD),
            task("plain", "x", OLD),
            task("web", "x", NEW),
        ],
        vec![goal(&["repair", "plain", "web"])],
    );
    board.goals[0].work[2].repository = "web".into();
    board.landing = 3;
    let rows = board.rows(Taker::Member);
    assert_eq!(candidates(&rows), ["repair", "web", "plain"]);
    assert_eq!(row(&rows, "plain")["last"], "3 landings wait");
    assert!(row(&rows, "repair")["last"].is_null());
    board.landing = 2;
    assert_eq!(
        candidates(&board.rows(Taker::Member)),
        ["repair", "plain", "web"]
    );
}

#[test]
fn routes_follow_take_explicit_main_and_dead_sessions_are_named() {
    let mut board = Board::new(
        vec![
            task("open", "x", OLD),
            task("main-role", "x", OLD),
            task("main-explicit", "x", OLD),
            task("peer", "x", OLD),
            task("dead", "x", OLD),
            task("mine", "x", OLD),
        ],
        vec![goal(&[
            "open",
            "main-role",
            "main-explicit",
            "peer",
            "dead",
            "mine",
        ])],
    );
    board.threads = vec![
        thread("open", None, None),
        thread("main-role", Some("main"), Some("main")),
        thread("main-explicit", Some("main"), None),
        thread("peer", Some("peer"), None),
        thread("dead", Some("closed-window"), None),
        thread("mine", Some("cron"), None),
    ];
    let all: HashSet<String> = board.journal.tasks.iter().map(|t| t.id.clone()).collect();
    let member = board.rows(Taker::Session {
        id: "cron",
        company: true,
        work: &all,
    });
    assert_eq!(candidates(&member), ["main-role", "mine", "open"]);
    assert_eq!(codes(&member, "main-explicit"), ["routed_elsewhere"]);
    assert_eq!(codes(&member, "peer"), ["routed_elsewhere"]);
    assert_eq!(codes(&member, "dead"), ["routed_unregistered"]);
    assert_eq!(row(&member, "dead")["route"], "unregistered");
    assert_eq!(
        row(&member, "peer")["blocked"][0]["detail"],
        "peer; main can return_thread"
    );
    let ungranted = board.rows(Taker::Session {
        id: "cron",
        company: false,
        work: &all,
    });
    assert_eq!(codes(&ungranted, "main-role"), ["routed_main"]);
    let only_open: HashSet<String> = ["open".to_owned()].into();
    let revoked = board.rows(Taker::Session {
        id: "cron",
        company: true,
        work: &only_open,
    });
    assert_eq!(candidates(&revoked), ["open"]);
    assert_eq!(codes(&revoked, "mine"), ["no_work_grant"]);
    let shown = board.rows(Taker::Member);
    assert_eq!(candidates(&shown), ["main-role", "open"]);
    assert_eq!(codes(&shown, "mine"), ["routed_elsewhere"]);
}

#[test]
fn a_sole_installation_incident_leaves_nothing_takeable_and_rest_names_it() {
    let id = format!("ws-state-build-{}", "0".repeat(32));
    let board = Board::new(vec![task(&id, "Investigate", OLD)], vec![goal(&[&id])]);
    let rows = board.rows(Taker::Member);
    assert!(candidates(&rows).is_empty());
    assert_eq!(codes(&rows, &id), ["automatic_incident"]);
    assert_eq!(rest(&rows)["main_only"], json!([id]));
    let plain = Board::new(vec![task("t", "x", OLD)], vec![goal(&["t"])]);
    assert!(rest(&plain.rows(Taker::Member)).is_null());
}

#[test]
fn taken_held_and_unfinished_phases_carry_their_reason() {
    let mut board = Board::new(
        vec![
            task("taken", "x", OLD),
            task("held", "x", OLD),
            task("running", "x", OLD),
            task("asked", "x", OLD),
        ],
        vec![goal(&["taken", "held", "running", "asked"])],
    );
    board.journal.tasks[0].current_sortie = Some("s1".into());
    board.threads[1].hold_seconds = 60;
    board.journal.tasks[2].state.phase = Phase::Running;
    board.goals[0].work[2].phase = Phase::Running;
    board.goals[0].work[3].undecided = true;
    let rows = board.rows(Taker::Member);
    assert!(candidates(&rows).is_empty());
    assert_eq!(codes(&rows, "taken"), ["taken"]);
    assert_eq!(codes(&rows, "held"), ["thread_held"]);
    assert_eq!(codes(&rows, "running"), ["phase"]);
    assert_eq!(codes(&rows, "asked"), ["question"]);
    let goal = &row(&rows, "asked")["goal"];
    assert_eq!(goal["remaining"], 1);
    assert!(goal.get("conditions").is_none());
}

#[test]
fn a_rejection_clearing_the_report_pointer_keeps_the_answered_comment_answered() {
    let mut rejected = reported(task("t", "x", OLD), NEW);
    rejected.latest_report = None;
    rejected.assessments = serde_json::from_value(json!([{"id": "a1", "report": "r-t",
        "basis": {"mission_revision": 1, "revision": 1, "generation": 1}, "consumer": "main",
        "verdict": "reject", "summary": "s", "evidence": [], "recorded_at": NEW}]))
    .unwrap();
    let mut board = Board::new(vec![rejected], vec![goal(&["t"])]);
    board.commander.insert("t".into(), OLD.into());
    let rows = board.rows(Taker::Member);
    assert_eq!(rows[0]["ground"], "recovery");
    assert_eq!(rows[0]["report"], "r-t");
    assert_eq!(rows[0]["rejection"], "a1");
    let mut fresh = Board::new(vec![task("u", "x", NEW)], vec![goal(&["u"])]);
    fresh.commander.insert("u".into(), OLD.into());
    assert_eq!(fresh.rows(Taker::Member)[0]["ground"], "goal");
}

#[test]
fn the_task_own_conversation_routes_it_even_after_a_side_discussion() {
    let mut board = Board::new(vec![task("t", "x", OLD)], vec![goal(&["t"])]);
    let mut side = thread("t", Some("peer"), None);
    side.id = "side-about-t".into();
    let mut own = thread("t", None, None);
    own.id = "t".into();
    board.threads = vec![side, own];
    let rows = board.rows(Taker::Member);
    assert_eq!(candidates(&rows), ["t"]);
    assert_eq!(rows[0]["route"], "open");
    board.threads.truncate(1);
    let rows = board.rows(Taker::Member);
    assert!(candidates(&rows).is_empty());
    assert_eq!(codes(&rows, "t"), ["no_conversation"]);
}

#[test]
fn the_take_the_board_names_is_the_first_the_shared_selection_offers() {
    let j = journal(vec![
        task("t1", "1. one", OLD),
        task("t2", "1. two", OLD),
        task("t3", "1. three", OLD),
    ]);
    let mut later = goal(&["t2", "t3"]);
    later.mission = "m2".into();
    let goals = vec![goal(&["t1"]), later];
    let named = |threads: &[Thread<()>], commander: &[(&str, &str)]| {
        let rows = member_rows(&j, &goals, threads, commander);
        let db = rusqlite::Connection::open_in_memory().unwrap();
        let perf = crate::workspace::perf::projection(Path::new("/nonexistent")).0;
        let next = next::project(
            &db,
            &j,
            (&goals, &rows),
            (threads, &[]),
            &perf,
            &HashMap::new(),
            None,
        )
        .unwrap()
        .unwrap();
        let first = first(&rows).map(str::to_owned);
        (next, first)
    };
    let open = [
        thread("t1", None, None),
        thread("t2", None, None),
        thread("t3", None, None),
    ];
    let (next, first) = named(&open, &[("t3", NEW)]);
    assert_eq!((next.action, next.task.as_deref()), ("take", Some("t3")));
    assert_eq!(next.mission.as_deref(), Some("m2"));
    assert_eq!(next.task, first);

    let mut gone = open.clone();
    gone[0].session = Some("closed-window".into());
    let (next, first) = named(&gone, &[]);
    assert_eq!((next.action, next.task.as_deref()), ("take", Some("t2")));
    assert_eq!(next.task, first);

    let held = open.map(|mut thread| {
        thread.session = Some("closed-window".into());
        thread
    });
    let (next, first) = named(&held, &[]);
    assert_eq!(first, None);
    assert_eq!(next.action, "stop");
    assert_eq!(next.reason, "not_takeable:t1:routed_unregistered");
}

#[path = "selection_released_tests.rs"]
mod released;
