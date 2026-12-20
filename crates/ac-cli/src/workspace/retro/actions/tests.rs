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
