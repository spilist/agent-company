use super::settled;

fn seen(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

fn at(old: &str, details: &[&str], now: u64) -> (String, Vec<String>) {
    settled(old, "tool", "input", &seen(details), false, true, now)
}

#[test]
fn a_fault_is_forgotten_only_by_a_success_after_a_quiet_time() {
    let (mut text, fresh) = at("", &["refused"], 1000);
    assert_eq!(fresh, seen(&["refused"]));
    for now in [1001, 1300, 1800] {
        text = at(&text, &[], now).0;
        let (next, fresh) = at(&text, &["refused"], now + 1);
        assert!(fresh.is_empty(), "{now}: {text}");
        text = next;
    }
    let (cleared, _) = at(&text, &[], 1801 + 600);
    assert_eq!(cleared, "");
    assert_eq!(at(&cleared, &["refused"], 3000).1, seen(&["refused"]));
}

#[test]
fn another_fault_is_told_and_is_not_a_success_of_the_first() {
    let (text, _) = at("", &["refused"], 1000);
    let (text, fresh) = at(&text, &["timed out"], 2000);
    assert_eq!(fresh, seen(&["timed out"]));
    assert!(at(&text, &["refused"], 3000).1.is_empty(), "{text}");
}

#[test]
fn each_route_no_longer_held_is_forgotten_on_its_own_age() {
    let held = |old: &str, ids: &[&str], tell, now| {
        settled(old, "stop", "route", &seen(ids), true, tell, now)
    };
    let (text, _) = held("", &["A", "B"], true, 1000);
    let (text, fresh) = held(&text, &["B"], false, 1700);
    assert_eq!(text, "stop route 1700 B\n");
    assert!(fresh.is_empty());
    let (_, fresh) = held(&text, &["A", "B"], true, 1701);
    assert_eq!(fresh, seen(&["A"]));
}

#[test]
fn each_channel_is_told_and_a_success_on_one_clears_both() {
    let (text, _) = at("", &["refused"], 1000);
    let (text, fresh) = settled(
        &text,
        "stop",
        "input",
        &seen(&["refused"]),
        false,
        true,
        1001,
    );
    assert_eq!(fresh, seen(&["refused"]));
    assert_eq!(at(&text, &[], 2000).0, "");
}

#[test]
fn a_fault_back_long_after_a_quick_success_is_told_as_new() {
    let (text, _) = at("", &["refused"], 1000);
    let (text, _) = at(&text, &[], 1300);
    let (text, fresh) = at(&text, &["refused"], 19000);
    assert_eq!(fresh, seen(&["refused"]));
    assert!(at(&text, &["refused"], 30000).1.is_empty(), "{text}");
}
