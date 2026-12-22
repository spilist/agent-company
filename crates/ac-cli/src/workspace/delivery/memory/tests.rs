use super::{acknowledged, observed, reminder_acknowledged, reminder_observed};

fn seen(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

fn told(
    old: &str,
    channel: &str,
    kind: &str,
    ids: &[&str],
    absent_succeeded: bool,
    tell: bool,
    now: u64,
) -> (String, Vec<String>) {
    let ids = seen(ids);
    let (mut text, due) = observed(old, channel, kind, &ids, absent_succeeded, tell, now);
    for one in &due {
        text = acknowledged(&text, channel, kind, &one.detail, one.since);
    }
    (text, due.into_iter().map(|one| one.detail).collect())
}

fn at(old: &str, details: &[&str], now: u64) -> (String, Vec<String>) {
    told(old, "tool", "input", details, false, true, now)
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
    let held =
        |old: &str, ids: &[&str], tell, now| told(old, "stop", "route", ids, true, tell, now);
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
    let (text, fresh) = told(&text, "stop", "input", &["refused"], false, true, 1001);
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

#[derive(Clone, Copy, Default)]
struct Fault {
    last: u64,
    succeeded: bool,
    known: bool,
    occurrence: u32,
    told: bool,
}

impl Fault {
    fn check(&mut self, observed: bool, success: bool, now: u64) {
        self.succeeded |= success;
        if self.known && self.succeeded && now - self.last >= 600 {
            self.known = false;
            self.told = false;
            self.occurrence += 1;
        }
        if observed {
            (self.last, self.succeeded, self.known) = (now, false, true);
        }
    }
}

const NAMES: [&str; 2] = ["A", "B"];

fn orders(left: &mut [u8], order: &mut Vec<usize>, all: &mut Vec<Vec<usize>>) {
    if left.iter().all(|left| *left == 0) {
        all.push(order.clone());
        return;
    }
    for hook in 0..left.len() {
        if left[hook] > 0 {
            left[hook] -= 1;
            order.push(hook);
            orders(left, order, all);
            order.pop();
            left[hook] += 1;
        }
    }
}

fn run(order: &[usize], seen_by: &[usize], dies: u32, gaps: u32) {
    let mut text = String::new();
    let mut plain = [Fault::default(); 2];
    let (mut now, mut checks) = (1000, 0);
    let mut shown = [const { None }; 3];
    let mut checked = [false; 3];
    let case = || format!("{order:?} {seen_by:?} dies {dies:b} gaps {gaps:b}");
    let check = |text: &mut String, plain: &mut [Fault; 2], what: usize, now: u64| {
        let ids: Vec<&str> = NAMES.get(what).into_iter().copied().collect();
        let (next, due) = observed(text, "tool", "input", &seen(&ids), false, true, now);
        *text = next;
        for (fault, state) in plain.iter_mut().enumerate() {
            state.check(fault == what, what == NAMES.len(), now);
        }
        let expected = plain.get(what).is_some_and(|state| !state.told);
        assert_eq!(!due.is_empty(), expected, "{}: {text}", case());
        due.into_iter()
            .next()
            .map(|due| (what, due, plain[what].occurrence))
    };
    for &hook in order {
        if !checked[hook] {
            checked[hook] = true;
            now += if gaps & (1 << checks) == 0 { 1 } else { 600 };
            checks += 1;
            shown[hook] = check(&mut text, &mut plain, seen_by[hook], now);
        } else if dies & (1 << hook) == 0
            && let Some((fault, due, occurrence)) = shown[hook].take()
        {
            text = acknowledged(&text, "tool", "input", &due.detail, due.since);
            plain[fault].told |= plain[fault].occurrence == occurrence;
        }
    }
    for (step, what) in [0, 1].into_iter().enumerate() {
        now += if gaps & (1 << (3 + step)) == 0 {
            1
        } else {
            600
        };
        check(&mut text, &mut plain, what, now);
    }
}

#[test]
fn a_fault_is_quiet_only_if_it_was_written_out_and_not_since_forgotten() {
    for hooks in [2, 3] {
        let mut all = Vec::new();
        orders(&mut vec![2; hooks], &mut Vec::new(), &mut all);
        for order in &all {
            for choice in 0..3_usize.pow(hooks as u32) {
                let seen_by: Vec<usize> = (0..hooks as u32)
                    .map(|hook| choice / 3_usize.pow(hook) % 3)
                    .collect();
                for dies in 0..1 << hooks {
                    for gaps in 0..1 << 5 {
                        run(order, &seen_by, dies, gaps);
                    }
                }
            }
        }
    }
}

#[test]
fn a_clock_set_back_does_not_keep_a_fault_from_being_forgotten() {
    let (text, _) = at("", &["refused"], 10_000);
    let (text, _) = at(&text, &[], 1000);
    assert_eq!(at(&text, &[], 1600).0, "");
}

fn remind(order: &[usize], seen_by: &[usize], dies: u32) {
    const LISTS: [&str; 3] = ["x", "y", "none"];
    let mut text = String::new();
    let (mut list, mut occurrence, mut told) = (2, 0, false);
    let mut shown = [None; 3];
    let mut checked = [false; 3];
    let mut checks = 0;
    let check = |text: &mut String, what: usize, stamp: u64, quiet: bool| {
        let (next, due) = reminder_observed(text, LISTS[what], what != 2, stamp);
        *text = next;
        assert_eq!(
            due.is_none(),
            quiet,
            "{order:?} {seen_by:?} dies {dies:b}: {text}"
        );
        due
    };
    let steps = order.iter().copied().map(Some).chain([None; 3]);
    for (at, step) in steps.enumerate() {
        let what = match step {
            Some(hook) if checked[hook] => {
                if dies & (1 << hook) == 0
                    && let Some((what, since, of)) = shown[hook]
                {
                    text = reminder_acknowledged(&text, LISTS[what], since);
                    told |= of == occurrence;
                }
                continue;
            }
            Some(hook) => seen_by[hook],
            None => (at - order.len()) % 2,
        };
        checks += 1;
        if what != list {
            (list, occurrence, told) = (what, occurrence + 1, false);
        }
        let due = check(&mut text, what, checks, what == 2 || told);
        if let Some(hook) = step {
            checked[hook] = true;
            shown[hook] = due.map(|since| (what, since, occurrence));
        }
    }
}

#[test]
fn a_reminder_is_quiet_only_if_it_was_written_out_and_the_list_has_not_changed() {
    for hooks in [2, 3] {
        let mut all = Vec::new();
        orders(&mut vec![2; hooks], &mut Vec::new(), &mut all);
        for order in &all {
            for choice in 0..3_usize.pow(hooks as u32) {
                let seen_by: Vec<usize> = (0..hooks as u32)
                    .map(|hook| choice / 3_usize.pow(hook) % 3)
                    .collect();
                for dies in 0..1 << hooks {
                    remind(order, &seen_by, dies);
                }
            }
        }
    }
}
