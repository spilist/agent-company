use super::*;

#[test]
fn configured_tick_preserves_observation_but_long_outage_restarts_it() {
    let gap = observation_gap_ms(180);
    assert_eq!(gap, 300_000);
    assert_eq!(rules::observing_since(180_000, 1, 360_000, gap), 1);
    assert_eq!(rules::observing_since(180_000, 1, 480_000, gap), 1);
    assert_eq!(rules::observing_since(180_000, 1, 480_001, gap), 480_001);
    assert_eq!(observation_gap_ms(u64::MAX), u64::MAX);
}
