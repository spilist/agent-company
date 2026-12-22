use super::*;

fn waiting(id: &str, waits: &[(&str, &[(&str, u64)])]) -> Task {
    let mut task = task(id, id, OLD);
    task.state.phase = Phase::Waiting;
    task.current_sortie = Some("t".into());
    task.sorties = serde_json::from_value(json!([{"id": "t", "owner": "cron",
        "basis": {"mission_revision": 1, "revision": 1, "generation": 1},
        "recorded_at": "2026-06-05T00:00:00Z"}]))
    .unwrap();
    task.latest_report = waits.last().map(|(report, _)| (*report).to_owned());
    task.reports = waits
        .iter()
        .map(|(report, after)| {
            let after: Vec<Value> = after
                .iter()
                .map(|(task, revision)| json!({"task": task, "revision": revision}))
                .collect();
            serde_json::from_value(json!({"id": report, "sortie": "t",
                "basis": {"mission_revision": 1, "revision": 1, "generation": 1}, "actor": "cron",
                "outcome": "waiting", "summary": "r", "resume_when": "w", "evidence": [],
                "after": after, "recorded_at": "2026-06-10T00:00:00Z"}))
            .unwrap()
        })
        .collect();
    task
}

fn at(id: &str, phase: Phase, revision: u64) -> Task {
    let mut task = task(id, id, OLD);
    task.state.phase = phase;
    task.state.revision = revision;
    for n in 2..=revision {
        let mut next = task.requirements().clone();
        next.revision = n;
        next.requirements = format!("{id} {n}");
        task.revisions.push(next);
    }
    task
}

#[test]
fn a_released_wait_is_takeable_by_a_company_member_and_named_by_the_board() {
    let board = |waiter: Task, prerequisite: Task| {
        let tasks = vec![waiter, prerequisite, task("r", "r", OLD)];
        let mut g = goal(&["w", "p", "r"]);
        for (work, task) in g.work.iter_mut().zip(&tasks) {
            work.phase = task.state.phase;
            let next = prerequisites::next_step(task, prerequisites::among(&tasks));
            work.resumes_by = next.map(|n| n.by);
        }
        let mut board = Board::new(tasks, vec![g]);
        board.threads[0] = thread("w", Some("peer"), None);
        board
    };
    let hold = || waiting("w", &[("ws-wait", &[("p", 2)])]);
    let takes = |b: &Board| candidates(&b.rows(Taker::Member));
    let ready = board(hold(), at("p", Phase::Accepted, 2));
    assert_eq!(takes(&ready), ["w", "r"]);
    assert_eq!(takes(&board(hold(), at("p", Phase::Reported, 2))), ["r"]);
    assert_eq!(takes(&board(hold(), at("p", Phase::Accepted, 3))), ["r"]);
    let mut uncertain = hold();
    uncertain.reports[0].outcome = crate::journal::types::Outcome::Uncertain;
    assert_eq!(takes(&board(uncertain, at("p", Phase::Accepted, 2))), ["r"]);
    let mut asked = board(hold(), at("p", Phase::Accepted, 2));
    asked.goals[0].work[0].undecided = true;
    assert_eq!(takes(&asked), ["r"]);

    let work = ["w".to_owned(), "r".to_owned()].into();
    let session = |id, company| Taker::Session {
        id,
        company,
        work: &work,
    };
    assert_eq!(
        codes(&ready.rows(session("cron", false)), "w"),
        ["routed_elsewhere"]
    );
    assert_eq!(
        row(&ready.rows(session("cron", true)), "w")["candidate"],
        true
    );
    assert_eq!(
        row(&ready.rows(session("peer", false)), "w")["candidate"],
        true
    );
    let mut open = board(hold(), at("p", Phase::Accepted, 2));
    open.threads[0].session = None;
    assert_eq!(
        codes(&open.rows(session("cron", false)), "w"),
        ["routed_open"]
    );

    let next = |b: &Board| {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        let perf = crate::workspace::perf::projection(Path::new("/nonexistent")).0;
        let rows = b.rows(Taker::Member);
        next::project(
            &db,
            &b.journal,
            (&b.goals, &rows),
            (&b.threads, &[]),
            &perf,
            &HashMap::new(),
            None,
        )
        .unwrap()
        .unwrap()
    };
    let named = next(&ready);
    assert_eq!((named.action, named.task.as_deref()), ("take", Some("w")));
    let mut held = board(hold(), at("p", Phase::Accepted, 2));
    held.goals[0].work[0].resumes_by = Some(prerequisites::By::Task("p".into()));
    held.journal.tasks[2].state.phase = Phase::Accepted;
    held.goals[0].work.remove(2);
    let named = next(&held);
    assert_eq!(named.action, "stop", "an open prerequisite has its own row");
    assert!(named.reason.starts_with("waits:w:"), "{}", named.reason);
}

#[test]
fn only_a_new_word_from_the_commander_or_main_continues_an_unheld_prose_wait() {
    let comment = |actor: &str, at: &str, amended: Option<&str>, seen: &[&str]| -> Comment {
        Comment {
            relay: None,
            sequence: 1,
            id: "c".into(),
            thread: "w".into(),
            actor: actor.into(),
            body: String::new(),
            recorded_at: at.into(),
            source: serde_json::from_value(json!({"session": "s", "event": "e", "snapshot": "x"}))
                .unwrap(),
            acknowledged_by: seen.iter().map(|s| (*s).to_owned()).collect(),
            retro_omitted: None,
            images: vec![],
            source_kind: String::new(),
            landing_review: false,
            report: None,
            report_commit: None,
            amended: amended.map(|at| crate::workspace::amendments::Amended {
                id: "a".into(),
                at: at.into(),
                digest: String::new(),
                original: String::new(),
                sequence: 1,
                body: String::new(),
            }),
            mark: crate::workspace::board::generated::Mark::Covered,
            main_at_write: false,
        }
    };
    let continues = |task: &Task, p: Task, comments: &[Comment]| {
        let tasks = [task.clone(), p];
        !unread(task, &tasks, (&["w"], comments), ("cron", Some("main"))).is_empty()
    };
    let p = |phase, revision| at("p", phase, revision);
    let prose = waiting("w", &[("ws-plain", &[])]);
    let mut relieved = comment("old-main", NEW, None, &[]);
    assert!(!continues(
        &prose,
        p(Phase::Running, 1),
        std::slice::from_ref(&relieved)
    ));
    relieved.main_at_write = true;
    assert!(continues(&prose, p(Phase::Running, 1), &[relieved]));
    let word = [comment("main", NEW, None, &[])];
    for (comments, expected) in [
        (vec![comment("main", NEW, None, &["cron"])], false),
        (vec![comment("peer", NEW, None, &[])], false),
        (vec![comment("cron", NEW, None, &[])], false),
        (vec![comment("commander", OLD, None, &[])], false),
        (
            vec![comment("main", "2026-06-09T23:59:59Z", None, &[])],
            true,
        ),
        (
            vec![comment("main", "2026-06-09T23:59:59Z", None, &["cron"])],
            false,
        ),
        (vec![comment("commander", OLD, Some(NEW), &[])], true),
        (vec![comment("main", NEW, None, &["other"])], true),
    ] {
        assert_eq!(
            continues(&prose, p(Phase::Running, 1), &comments),
            expected,
            "{}",
            json!(comments)
        );
    }
    let held = waiting("w", &[("ws-wait", &[("p", 1)])]);
    assert!(!continues(&held, p(Phase::Running, 1), &word));
    let over = waiting("w", &[("ws-wait", &[("p", 1)]), ("ws-plain", &[])]);
    assert!(!continues(&over, p(Phase::Running, 1), &word));
    assert!(!continues(&over, p(Phase::Accepted, 2), &word));
    assert!(continues(&over, p(Phase::Accepted, 1), &word));
}
