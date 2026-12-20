use super::{Record, latest};
use crate::workspace::board::generated::Effect;

fn claim(effect: Effect, sequence: Option<i64>) -> Record {
    Record {
        effect,
        evidence: "seen".into(),
        at: "2026-12-20T00:00:00.000Z".into(),
        sequence,
        actor: "commander".into(),
    }
}

#[test]
fn claims_tied_in_the_clock_without_an_exact_order_count_as_none_whatever_their_order() {
    let all = [
        claim(Effect::Improved, Some(3)),
        claim(Effect::Recurred, None),
        claim(Effect::Improved, Some(5)),
    ];
    assert!(latest(&all, "judge").is_none());
    let reversed = [all[2].clone(), all[1].clone(), all[0].clone()];
    assert!(latest(&reversed, "judge").is_none());
}

#[test]
fn exact_sequence_orders_unamended_claims_and_agreeing_ties_stand() {
    let ordered = [
        claim(Effect::Recurred, Some(3)),
        claim(Effect::Improved, Some(5)),
    ];
    assert_eq!(latest(&ordered, "judge").unwrap().effect, Effect::Improved);
    let agreeing = [claim(Effect::Stopped, None), claim(Effect::Stopped, None)];
    assert_eq!(latest(&agreeing, "judge").unwrap().effect, Effect::Stopped);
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
