use super::{Scope, next};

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
