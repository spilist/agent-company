use super::{Scope, next};

fn held(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

#[test]
fn a_held_route_check_removes_only_the_recovered_lines_it_saw_before_looking() {
    let seen = "stop route B\ntool route B\nstop route A\n";
    let (text, fresh) = next(
        seen,
        seen,
        "tool",
        "route",
        &held(&["B"]),
        Scope::Held { tell: true },
    );
    assert_eq!(text, "stop route B\ntool route B\n");
    assert!(fresh.is_empty());
}

#[test]
fn a_slower_route_check_keeps_a_break_recorded_after_it_looked() {
    let seen = "stop route B\ntool route B\n";
    let old = "stop route B\ntool route B\nstop route A\n";
    let (text, fresh) = next(
        old,
        seen,
        "tool",
        "route",
        &held(&["B"]),
        Scope::Held { tell: true },
    );
    assert_eq!(text, old, "the Stop that told A's break keeps its memory");
    assert!(fresh.is_empty());
}

#[test]
fn a_slower_recovery_keeps_a_fault_recorded_after_it_looked() {
    let old = "stop outage HTTP 502\n";
    let (text, fresh) = next(old, "", "tool", "outage", &[], Scope::Channel);
    assert_eq!(text, old);
    assert!(fresh.is_empty());
    let (text, _) = next(old, old, "tool", "outage", &[], Scope::Channel);
    assert_eq!(
        text, "",
        "a recovery that saw the fault clears it on both channels"
    );
}

#[test]
fn a_silent_route_check_only_prunes() {
    let seen = "stop route A\nstop route B\n";
    let (text, fresh) = next(
        seen,
        seen,
        "tool",
        "route",
        &held(&["B", "C"]),
        Scope::Held { tell: false },
    );
    assert_eq!(text, "stop route B\n");
    assert!(fresh.is_empty());
}
