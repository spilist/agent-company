use super::{QUIET_SECONDS, Scope, TIMED_OUT, next, settled};

fn held(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

#[test]
fn a_held_route_check_clears_recovered_routes_on_both_channels_and_keeps_held_ones() {
    let old = "stop route B\ntool route B\nstop route A\n";
    let (text, fresh) = next(
        old,
        "tool",
        "route",
        &held(&["B"]),
        Scope::Held { tell: true },
    );
    assert_eq!(text, "stop route B\ntool route B\n");
    assert!(fresh.is_empty());
}

#[test]
fn a_changed_fault_on_one_channel_keeps_the_other_channel_memory() {
    let old = "stop outage HTTP 502\ntool outage HTTP 502\n";
    let (text, fresh) = next(old, "tool", "outage", &held(&["HTTP 503"]), Scope::Channel);
    assert_eq!(text, "stop outage HTTP 502\ntool outage HTTP 503\n");
    assert_eq!(fresh, held(&["HTTP 503"]));
    let (text, _) = next(&text, "tool", "outage", &[], Scope::Channel);
    assert_eq!(text, "", "recovery clears the fault on both channels");
}

#[test]
fn a_silent_route_check_only_prunes() {
    let old = "stop route A\nstop route B\n";
    let (text, fresh) = next(
        old,
        "tool",
        "route",
        &held(&["B", "C"]),
        Scope::Held { tell: false },
    );
    assert_eq!(text, "stop route B\n");
    assert!(fresh.is_empty());
}

#[test]
fn alternating_timeouts_are_one_fault_until_a_success_after_a_quiet_time() {
    let timeout = held(&[TIMED_OUT]);
    let at = |old: &str, details: &[String], now| {
        settled(old, "tool", "input", details, Scope::Channel, now)
    };
    let (mut text, fresh) = at("", &timeout, 1000);
    assert_eq!(fresh, timeout);
    for now in [1001, 1300, 1800] {
        text = at(&text, &[], now).0;
        let (next, fresh) = at(&text, &timeout, now + 1);
        assert!(fresh.is_empty(), "{now}: {text}");
        text = next;
    }
    let (kept, fresh) = at(&text, &held(&["Controller returned HTTP 502."]), 1802);
    assert_eq!(fresh.len(), 1, "a different fault is told");
    assert!(at(&kept, &timeout, 1803).1.is_empty(), "{kept}");
    let (cleared, _) = at(&text, &[], 1801 + QUIET_SECONDS);
    assert_eq!(cleared, "");
    assert_eq!(at(&cleared, &timeout, 3000).1, timeout);
}

#[test]
fn a_refused_check_clears_at_the_next_success() {
    let refused = held(&["Controller returned HTTP 409."]);
    let (text, _) = settled("", "tool", "input", &refused, Scope::Channel, 1000);
    let (text, _) = settled(&text, "tool", "input", &[], Scope::Channel, 1001);
    assert_eq!(text, "");
}
