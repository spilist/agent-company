use super::generated::{self, Status, Thread};
use crate::{
    journal::generated::Phase,
    workspace::types::{Attention, Level},
};
use serde_json::{Value, json};

const PHASES: [Phase; 6] = [
    Phase::Ready,
    Phase::Running,
    Phase::Waiting,
    Phase::Reported,
    Phase::Accepted,
    Phase::Cancelled,
];

fn lean(cases: &[Value]) -> Vec<Value> {
    crate::test_lean::evaluate_operation("journal", "board-eval", &cases)
}

#[test]
fn generated_standing_matches_lean_for_every_combination_of_facts() {
    let mut cases = vec![];
    let mut results = vec![];
    for raised in [
        Attention::Owner,
        Attention::Main,
        Attention::Commander,
        Attention::None,
    ] {
        for phase in PHASES.map(Some).into_iter().chain([None]) {
            for bits in 0..1024 {
                let [
                    asked,
                    consumer,
                    outdated,
                    framed,
                    current,
                    published,
                    verified,
                    owned,
                    commander,
                    pending,
                ] = std::array::from_fn(|i| bits & (1 << i) != 0);
                cases.push(json!({"rule":"status","asked":asked,"consumer":consumer,"outdated":outdated,"framed":framed,"current":current,"raised":raised,"published":published,"verified":verified,"phase":phase,"owned":owned,"commander":commander,"pending":pending}));
                let thread = Thread {
                    asked,
                    consumer,
                    outdated,
                    framed,
                    current,
                    raised: raised.clone(),
                    published,
                    verified,
                    phase,
                    owned,
                    commander,
                    pending,
                };
                let status = generated::status(&thread);
                results.push(json!({"state":status.name(),"phase":match status { Status::Work(phase) => Some(phase), _ => None },"label":status.label(false),"spoken":status.label(true),"needs_me":generated::needs_me(&thread)}));
            }
        }
    }
    assert_eq!(results, lean(&cases));
}

#[test]
fn generated_question_goal_message_and_condition_readings_match_lean() {
    let mut cases = vec![];
    let mut results = vec![];
    for [answered, superseded, current, mine] in
        (0..16).map(|bits| std::array::from_fn(|i| bits & (1 << i) != 0))
    {
        cases.push(json!({"rule":"asking","answered":answered,"superseded":superseded,"current":current,"mine":mine}));
        results.push(json!(generated::asking(
            answered, superseded, current, mine
        )));
    }
    let mut works: Vec<Vec<Phase>> = vec![vec![]];
    for first in PHASES {
        works.push(vec![first]);
        for second in PHASES {
            works.push(vec![first, second]);
        }
    }
    works.push(vec![Phase::Accepted, Phase::Running, Phase::Cancelled]);
    works.push(vec![Phase::Accepted, Phase::Cancelled, Phase::Accepted]);
    for phase in PHASES {
        cases.push(json!({"rule":"phase","phase":phase}));
        results.push(json!(generated::phase_label(phase)));
    }
    for work in works {
        cases.push(json!({"rule":"goal","work":work}));
        results.push(json!(generated::goal_closed(&work)));
    }
    for adopted in [None, Some(0), Some(2)] {
        for interpreted in [None, Some(0), Some(2)] {
            for index in 0..4 {
                cases.push(json!({"rule":"mark","adopted":adopted,"interpreted":interpreted,"index":index}));
                results.push(json!(generated::mark(adopted, interpreted, index)));
            }
        }
    }
    for level in [Level::Ok, Level::Attention, Level::Unknown] {
        cases.push(json!({"rule":"urgency","level":level}));
        results.push(json!(generated::urgency(level)));
    }
    assert_eq!(results, lean(&cases));
}

#[test]
fn generated_interpretation_currency_matches_lean_around_equal_later_and_unreadable_times() {
    let entries: [&[Option<u64>]; 11] = [
        &[Some(6), Some(4)],
        &[None, Some(4)],
        &[Some(4), Some(5), Some(3)],
        &[],
        &[Some(4)],
        &[Some(5)],
        &[Some(6)],
        &[None],
        &[Some(4), None],
        &[Some(4), Some(6)],
        &[Some(3), Some(4)],
    ];
    let mut cases = vec![];
    let mut results = vec![];
    for basis in [false, true] {
        for frame in [None, Some(5)] {
            for entries in entries {
                cases.push(json!({"rule":"frame","basis":basis,"frame":frame,"entries":entries}));
                results.push(json!(generated::frame_current(basis, frame, entries)));
            }
        }
    }
    assert_eq!(results, lean(&cases));
}

#[test]
fn generated_concern_matches_lean_for_links_targets_interpretations_and_unrelated_work() {
    let journal = [
        ("task-a", "goal-a"),
        ("task-b", "goal-a"),
        ("task-c", "goal-c"),
    ];
    let interpretations = [
        ("here", "goal-c"),
        ("sibling", "task-a"),
        ("here", "task-b"),
    ];
    let mut cases = vec![];
    let mut results = vec![];
    for target in [None, Some("task-a"), Some("goal-a"), Some("elsewhere")] {
        for links in [
            &[][..],
            &["task-c"],
            &["goal-a", "task-c"],
            &["task-a", "task-a"],
        ] {
            for interpretations in [
                &interpretations[..0],
                &interpretations[..2],
                &interpretations[1..],
            ] {
                for journal in [&journal[..0], &journal[..], &journal[2..]] {
                    cases.push(json!({"rule":"concerned","thread":"here","target":target,"links":links,"interpretations":interpretations,"journal":journal}));
                    results.push(json!(generated::concerned(
                        &generated::named("here", target, links, interpretations),
                        journal
                    )));
                }
            }
        }
    }
    assert_eq!(results, lean(&cases));
}
