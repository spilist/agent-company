use super::effect::{Record, latest};
use super::layout::{BODY_BUDGET, Row, within};
use crate::board::generated::Effect;

fn claim(effect: Effect, sequence: Option<i64>) -> Record {
    Record {
        effect,
        evidence: "seen".into(),
        at: "2026-12-20T00:00:00.000Z".into(),
        sequence,
        actor: "commander".into(),
        main: false,
        stand_in: false,
    }
}

#[test]
fn an_improvement_opens_with_counts_that_show_fewer_occurrences() {
    use super::counts::reading;
    for enough in [
        "9/12->1/10 nudges",
        "9/12→1/10 nudges per day",
        "9/12 -> 1/10 nudges",
        "9 / 12 → 1 / 10, nudges",
        "9/12회 → 1/10회. 재촉 기록",
        "9/12->1/10(log-3)",
        "3/3->0/3 runs",
        "90/300->45/300 runs",
        "4000000000/4294967295->1/4294967295 calls",
    ] {
        assert_eq!(reading(enough), Ok(()), "{enough}");
    }
    let unread = "횟수를 읽지 못함";
    let short = "기회 또는 감소 부족";
    for (claim, reason) in [
        ("timing compared", unread),
        ("nudges 9/12->1/10 runs", unread),
        ("9->1 runs", unread),
        ("9/12 runs", unread),
        ("9/12->x/10 runs", unread),
        ("9/12->1/1,000 runs", unread),
        ("9/12->1/4294967296 runs", unread),
        ("13/12->1/10 runs", "횟수가 기회보다 많음"),
        ("9/12->11/10 runs", "횟수가 기회보다 많음"),
        ("9/12->1/10", "횟수 뒤 설명 없음"),
        ("9/12->1/10회.", "횟수 뒤 설명 없음"),
        ("1/7->0/2 runs", short),
        ("2/2->0/9 runs", short),
        ("9/10->8/10 runs", short),
        ("9/100->1/10 runs", short),
        ("90/300->87/300 runs", short),
    ] {
        assert_eq!(reading(claim), Err(reason), "{claim}");
    }
}

#[test]
fn a_shortened_row_keeps_the_problem_the_standing_and_why_a_claim_does_not_count() {
    use super::layout::{ACCEPTED_SLICE, ROW_LIMIT, compact_accepted_row, compact_row};
    let id = format!("ws-{}", "k".repeat(96));
    let title = format!("재촉이 잦다 {}", "가".repeat(100));
    let words = "근거".repeat(100);
    for (effect, evidence, standing) in [
        (Effect::Recurred, None, "재발"),
        (Effect::Recurred, Some(words.clone()), "재발 · 근거 "),
        (Effect::Stopped, Some(words.clone()), "추적 중단 · 근거 "),
        (
            Effect::Improved,
            Some(format!("9/12->1/10 {words}")),
            "효과 확인 · 근거 ",
        ),
        (
            Effect::Unobserved,
            Some("9 to 1 ".repeat(60)),
            "효과 미확인(횟수를 읽지 못함) · 근거 ",
        ),
        (
            Effect::Unobserved,
            Some(format!("9/10->8/10 {words}")),
            "효과 미확인(기회 또는 감소 부족) · 근거 ",
        ),
    ] {
        let record = evidence.map(|evidence| Record {
            evidence,
            actor: "a".repeat(500),
            ..claim(effect, Some(1))
        });
        let line = compact_accepted_row(&id, &title, effect, &record);
        assert!(
            line.starts_with(&format!("\n- {id} · 재촉이 잦다 ")),
            "{line}"
        );
        assert!(
            line.contains(&format!("… · 과제 수락 · {standing}")),
            "{line}"
        );
        assert!(record.is_none() || line.contains("… ("), "{line}");
        assert!(line.len() <= ROW_LIMIT, "{}", line.len());
    }
    let open = compact_row(&id, &"가".repeat(500), "진행 중");
    assert!(open.starts_with(&format!("\n- {id} · ")) && open.ends_with("… · 진행 중"));
    assert!(open.len() <= ROW_LIMIT, "{}", open.len());
    const { assert!(2 * ROW_LIMIT <= ACCEPTED_SLICE) };
}

#[test]
fn the_latest_claim_stands_unless_equal_times_without_an_order_disagree() {
    use Effect::{Improved, Recurred, Stopped};
    for (claims, stands) in [
        (
            vec![(Recurred, Some(3)), (Improved, Some(5))],
            Some(Improved),
        ),
        (vec![(Stopped, None), (Stopped, None)], Some(Stopped)),
        (
            vec![(Improved, Some(3)), (Recurred, None), (Improved, Some(5))],
            None,
        ),
    ] {
        let mut all: Vec<_> = claims.into_iter().map(|(e, at)| claim(e, at)).collect();
        for _ in 0..2 {
            assert_eq!(latest(&all, |_| true).map(|r| r.effect), stands);
            all.reverse();
        }
    }
}

#[test]
fn only_a_row_above_the_open_goal_line_counts_as_listed() {
    let mut db = rusqlite::Connection::open_in_memory().unwrap();
    crate::journal::store::begin(&mut db)
        .unwrap()
        .commit()
        .unwrap();
    db.execute_batch(
        "INSERT INTO workspace_threads(id,target_key,target,revision,generation) VALUES ('t','main','{}',1,1);
         INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest)
         VALUES ('retro-body','t','controller','회고
- ws-listed · refers to ws-named · 진행 중
- 외 1건
열린 목표 1 / 5
- ws-later · section line only','2026-01-02T00:00:00Z','{}','x');
         INSERT INTO workspace_retros(id,thread,window_start,window_end,next_proposal,created_at)
         VALUES ('retro','t','2026-01-01T00:00:00Z','2026-01-02T00:00:00Z','','2026-01-02T00:00:00Z');",
    )
    .unwrap();
    let seen = |task| super::last_listed(&db, task).unwrap().is_some();
    assert!(seen("ws-listed"));
    for task in ["ws-list", "ws-named", "ws-later"] {
        assert!(!seen(task), "{task}");
    }
}

#[test]
fn every_group_keeps_its_share_and_spare_room_is_filled() {
    let rows = |group: &str, count: usize| -> Vec<Row> {
        let row = |n| Row {
            id: format!("{group}{n}"),
            line: "x".repeat(300),
            ..Row::default()
        };
        (0..count).map(row).collect()
    };
    let shown = |sizes: [usize; 3]| {
        let [fresh, awaiting, unfinished] = sizes;
        let groups = [rows("f", fresh), rows("a", awaiting), rows("u", unfinished)];
        let chosen = within(BODY_BUDGET, groups);
        ["f", "a", "u"].map(|g| chosen.iter().filter(|r| r.id.starts_with(g)).count())
    };
    assert_eq!(shown([9, 9, 9]), [2, 3, 1]);
    assert_eq!(shown([9, 1, 1]), [4, 1, 1]);
    assert_eq!(shown([0, 9, 0]), [0, 6, 0]);
}
