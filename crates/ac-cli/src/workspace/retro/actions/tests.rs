use super::{Record, latest};
use crate::workspace::board::generated::Effect;

fn claim(effect: Effect, sequence: Option<i64>) -> Record {
    Record {
        effect,
        evidence: "seen".into(),
        at: "2026-12-20T00:00:00.000Z".into(),
        sequence,
        actor: "commander".into(),
        main: false,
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
        ("0/10->0/10 runs", short),
        ("1/10->9/12 runs", short),
        ("90/300->87/300 runs", short),
        ("1000/2000->997/2000 runs", short),
    ] {
        assert_eq!(reading(claim), Err(reason), "{claim}");
    }
}

#[test]
fn a_shortened_row_still_says_why_an_improvement_does_not_count() {
    use super::layout::{ROW_LIMIT, compact_accepted_row};
    let mut record = claim(Effect::Improved, Some(1));
    record.evidence = format!("9/12->1/10 {}", "근거".repeat(100));
    record.actor = "a".repeat(500);
    for (evidence, reason) in [
        ("9 to 1 ".repeat(60), "횟수를 읽지 못함"),
        (
            format!("9/10->8/10 {}", "가".repeat(200)),
            "기회 또는 감소 부족",
        ),
    ] {
        record.evidence = evidence;
        let id = format!("ws-{}", "k".repeat(96));
        let line = compact_accepted_row(
            &id,
            &"가".repeat(100),
            Effect::Unobserved,
            &Some(record.clone()),
        );
        assert!(
            line.contains(&format!("효과 미확인({reason}) · 근거 ")),
            "{line}"
        );
        assert!(line.len() <= ROW_LIMIT, "{}", line.len());
    }
}

#[test]
fn a_long_accepted_row_still_names_the_problem() {
    use super::layout::{ROW_LIMIT, compact_accepted_row};
    let id = format!("ws-{}", "k".repeat(96));
    let title = format!("재촉이 잦다 {}", "가".repeat(100));
    let mut record = claim(Effect::Recurred, Some(1));
    record.evidence = "근거".repeat(100);
    record.actor = "a".repeat(500);
    for record in [None, Some(record)] {
        let line = compact_accepted_row(&id, &title, Effect::Recurred, &record);
        assert!(
            line.starts_with(&format!("\n- {id} · 재촉이 잦다 ")),
            "{line}"
        );
        assert!(line.contains(" · 과제 수락 · 재발"), "{line}");
        assert!(line.len() <= ROW_LIMIT, "{}", line.len());
    }
}

#[test]
fn claims_tied_in_the_clock_without_an_exact_order_count_as_none_whatever_their_order() {
    let all = [
        claim(Effect::Improved, Some(3)),
        claim(Effect::Recurred, None),
        claim(Effect::Improved, Some(5)),
    ];
    assert!(latest(&all, |_| true).is_none());
    let reversed = [all[2].clone(), all[1].clone(), all[0].clone()];
    assert!(latest(&reversed, |_| true).is_none());
}

#[test]
fn exact_sequence_orders_unamended_claims_and_agreeing_ties_stand() {
    let ordered = [
        claim(Effect::Recurred, Some(3)),
        claim(Effect::Improved, Some(5)),
    ];
    assert_eq!(latest(&ordered, |_| true).unwrap().effect, Effect::Improved);
    let agreeing = [claim(Effect::Stopped, None), claim(Effect::Stopped, None)];
    assert_eq!(latest(&agreeing, |_| true).unwrap().effect, Effect::Stopped);
}

#[test]
fn stopped_reads_as_traced_not_confirmed() {
    use super::effect_label;
    assert_eq!(effect_label(Effect::Stopped), "추적 중단");
    assert_eq!(effect_label(Effect::Improved), "효과 확인");
}

#[test]
fn compact_rows_bound_maximum_length_inputs_and_fit_two_in_the_slice() {
    use super::Record;
    use super::layout::{ACCEPTED_SLICE, ROW_LIMIT, compact_accepted, compact_row};
    let record = Some(Record {
        effect: Effect::Improved,
        evidence: "근거".repeat(100),
        at: "2026-12-20T00:00:00.000Z".into(),
        sequence: Some(1),
        actor: "a".repeat(500),
        main: false,
    });
    let id = format!("ws-{}", "k".repeat(96));
    let prefix = format!("\n- {id} · 과제 수락 · ");
    let shown = compact_accepted(Effect::Improved, &record, ROW_LIMIT - prefix.len());
    let line = format!("{prefix}{shown}");
    assert!(line.len() <= ROW_LIMIT, "{}", line.len());
    assert!(line.contains("효과 확인"));
    assert!(line.contains("근거"));
    assert!(line.contains('…'));
    assert!(2 * line.len() <= ACCEPTED_SLICE, "{}", 2 * line.len());
    let open = compact_row(&id, &"가".repeat(500), "진행 중");
    assert!(open.len() <= ROW_LIMIT, "{}", open.len());
    assert!(open.starts_with(&format!("\n- {id} · ")));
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
