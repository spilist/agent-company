use super::support::{next_retro, standing_of};
use super::{Workspace, json, until};
use std::time::Duration;

fn setup() -> (Workspace, String) {
    let mut w = Workspace::new();
    w.apply(
        "retro-early",
        "commander",
        json!({"operation":"retro","hour":0,"minute":0,"period_hours":24,"reason":"Make the first retro due at any wall clock"}),
    );
    super::super::conversation::start(&w);
    w.apply(
        "seed",
        "commander",
        json!({"operation":"open","title":"seed","body":"Review a change","requirements":"Check publication","session":"worker-a","consumer":"commander"}),
    );
    w.stop();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_settings SET value = CAST(strftime('%s','now','-2 days') AS INTEGER) WHERE key='retro_install_unix'",
        [],
    )
    .unwrap();
    drop(db);
    w.start();
    until("the first retro appears", 90, || {
        !w.show()["retro"]["latest"].is_null()
    });
    let view = w.show();
    let thread = view["retro"]["latest"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    (w, thread)
}

fn mission(w: &Workspace) -> String {
    w.show()["journal"]["missions"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn link(w: &Workspace, thread: &str, mission: &str, key: &str, title: &str) -> String {
    w.apply(key,"commander",json!({"operation":"work","thread":thread,"basis":super::super::delegation::basis(w,thread),"mission":mission,"mission_revision":1,"title":title,"requirements":"Compare the next run","consumer":"commander","session":"worker-a"}))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn accept(w: &Workspace, task: &str, key: &str) {
    let taken = w.apply(
        &format!("{key}-take"),
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis_for(task)}),
    );
    let sortie = taken["result"]["key"].as_str().unwrap().to_owned();
    w.apply(
        &format!("{key}-result"),
        "worker-a",
        json!({"operation":"report","task":task,"expected":w.basis_for(task),"sortie":sortie,"summary":"Measured","evidence":[{"reference":"run","observation":"Timing recorded"}]}),
    );
    w.apply(
        &format!("{key}-accept"),
        "commander",
        json!({"operation":"assess","task":task,"expected":w.basis_for(task),"report":format!("ws-{key}-result"),"verdict":"accept","summary":"Baseline recorded","evidence":[{"reference":"run","observation":"Counterexample: missing baseline.\nRuled out by both timings."}]}),
    );
}

fn listed(w: &Workspace, retro: &str) -> Vec<String> {
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.prepare("SELECT task FROM workspace_retro_tasks WHERE retro=?1 ORDER BY task")
        .unwrap()
        .query_map([retro], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn latest(w: &Workspace) -> String {
    w.show()["retro"]["latest"]["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn row<'a>(body: &'a str, task: &str) -> &'a str {
    body.lines()
        .find(|line| line.starts_with(&format!("- {task} · ")))
        .unwrap_or_else(|| panic!("missing row for {task}: {body}"))
}

#[test]
fn full_retros_with_open_work_keep_listing_accepted_until_improved() {
    let (mut w, thread) = setup();
    let mission = mission(&w);
    let long = "가".repeat(48);
    let target = link(&w, &thread, &mission, "zz-target", &long);
    let mut open = Vec::new();
    for i in 0..14 {
        open.push(link(&w, &thread, &mission, &format!("f{i:02}"), &long));
    }
    accept(&w, &target, "trial");

    let first = next_retro(&mut w);
    assert!(first.contains(&format!("- {target} · ")), "{first}");
    assert!(first.contains("외 "), "{first}");
    assert!(listed(&w, &latest(&w)).contains(&target));
    assert!(open.iter().any(|task| first.contains(task)), "{first}");

    let second = next_retro(&mut w);
    row(&second, &target);
    assert!(second.contains("외 "), "{second}");
    assert!(listed(&w, &latest(&w)).contains(&target));
    assert!(open.iter().any(|task| second.contains(task)), "{second}");

    std::thread::sleep(Duration::from_millis(3));
    w.apply(
        "improved",
        "commander",
        json!({"operation":"comment","thread":target,"body":format!("ac:effect:improved {target} timing compared")}),
    );
    let standing = standing_of(&w, &target);
    assert!(
        standing.starts_with("Complete · 효과 확인 · 근거 timing compared (commander)"),
        "{standing}"
    );

    let third = next_retro(&mut w);
    assert!(!third.contains(&format!("\n- {target} · ")), "{third}");
    assert!(open.iter().any(|task| third.contains(task)), "{third}");
}

#[test]
fn fresh_overflow_and_awaiting_rotation_keep_second_looks() {
    let (mut w, thread) = setup();
    let mission = mission(&w);
    let long = "가".repeat(48);
    let mut open = Vec::new();
    for i in 0..12 {
        open.push(link(&w, &thread, &mission, &format!("f{i:02}"), &long));
    }
    let mut accepted = Vec::new();
    for i in 0..8 {
        let task = link(&w, &thread, &mission, &format!("p{i:02}"), &long);
        accept(&w, &task, &format!("acc{i:02}"));
        accepted.push(task);
        std::thread::sleep(Duration::from_millis(2));
    }

    let first = next_retro(&mut w);
    let first_listed = listed(&w, &latest(&w));
    let omitted_fresh: Vec<String> = accepted
        .iter()
        .filter(|task| !first_listed.contains(task))
        .cloned()
        .collect();
    assert!(!omitted_fresh.is_empty(), "{first} {first_listed:?}");
    let late = omitted_fresh[0].clone();
    let waiting_first = accepted
        .iter()
        .find(|task| first_listed.contains(task))
        .unwrap()
        .clone();

    let _second = next_retro(&mut w);
    let second_listed = listed(&w, &latest(&w));
    assert!(second_listed.contains(&late), "{late} {second_listed:?}");
    assert!(
        second_listed.contains(&waiting_first),
        "{waiting_first} {second_listed:?}"
    );
    std::thread::sleep(Duration::from_millis(3));
    w.apply(
        "improved-early",
        "commander",
        json!({"operation":"comment","thread":waiting_first,"body":format!("ac:effect:improved {waiting_first} compared timing")}),
    );
    let standing = standing_of(&w, &waiting_first);
    assert!(standing.contains("효과 확인"), "{standing}");

    let mut looks = usize::from(second_listed.contains(&late));
    for _ in 0..8 {
        if looks >= 2 {
            break;
        }
        let _ = next_retro(&mut w);
        let now = listed(&w, &latest(&w));
        assert!(now.iter().any(|task| accepted.contains(task)), "{now:?}");
        if now.contains(&late) {
            looks += 1;
        }
    }
    assert!(looks >= 2, "{late} looks={looks}");
}

#[test]
fn stopped_is_labeled_traced_not_improved_on_goal_board_and_fresh_retro_row() {
    let (mut w, thread) = setup();
    let mission = mission(&w);
    let target = link(&w, &thread, &mission, "stop-target", "Stop the experiment");
    accept(&w, &target, "stop");
    std::thread::sleep(Duration::from_millis(3));
    w.apply(
        "stopped",
        "commander",
        json!({"operation":"comment","thread":target,"body":format!("ac:effect:stopped {target} no longer needed")}),
    );
    let standing = standing_of(&w, &target);
    assert!(
        standing.contains("Complete · 추적 중단 · 근거 no longer needed (commander)"),
        "{standing}"
    );
    assert!(!standing.contains("효과 확인"), "{standing}");

    let fresh = next_retro(&mut w);
    let line = row(&fresh, &target);
    assert!(line.contains("추적 중단"), "{line}");
    assert!(line.contains("근거 no longer needed (commander)"), "{line}");
    assert!(!line.contains("효과 확인"), "{line}");
    assert!(listed(&w, &latest(&w)).contains(&target));

    let later = next_retro(&mut w);
    assert!(!later.contains(&format!("\n- {target} · ")), "{later}");
    let standing = standing_of(&w, &target);
    assert!(standing.contains("추적 중단"), "{standing}");
    assert!(!standing.contains("효과 확인"), "{standing}");
}

#[test]
fn open_rows_fill_the_budget_and_rotate() {
    let (mut w, thread) = setup();
    let mission = mission(&w);
    let long = "가".repeat(48);
    let mut open = Vec::new();
    for i in 0..16 {
        open.push(link(&w, &thread, &mission, &format!("f{i:02}"), &long));
    }
    let first = next_retro(&mut w);
    let first_listed = listed(&w, &latest(&w));
    assert!(first.contains("외 "), "{first}");
    assert!(first_listed.len() >= 4, "{first_listed:?}");
    assert!(first_listed.len() < open.len(), "{first_listed:?}");
    for task in &first_listed {
        let line = row(&first, task);
        assert!(line.len() < 384, "{} {}", line.len() + 1, line);
    }

    let second = next_retro(&mut w);
    let second_listed = listed(&w, &latest(&w));
    assert!(
        second_listed
            .iter()
            .any(|task| !first_listed.contains(task)),
        "{first_listed:?} {second_listed:?}"
    );
    assert!(second.contains("외 "), "{second}");
    let union: std::collections::HashSet<_> =
        first_listed.iter().chain(second_listed.iter()).collect();
    assert!(union.len() > first_listed.len(), "{union:?}");
}

#[test]
fn a_maximum_length_accepted_row_stays_inside_the_row_cap() {
    let (mut w, thread) = setup();
    let mission = mission(&w);
    let key = "k".repeat(96);
    let target = link(&w, &thread, &mission, &key, &"가".repeat(48));
    accept(&w, &target, "big");
    std::thread::sleep(Duration::from_millis(3));
    w.apply(
        "not-yet",
        "commander",
        json!({"operation":"comment","thread":target,"body":format!("ac:effect:not-yet {target} {}", "근거".repeat(100))}),
    );
    let body = next_retro(&mut w);
    let line = row(&body, &target);
    assert!(line.len() < 384, "{} {}", line.len() + 1, line);
    assert!(line.contains(&target), "{line}");
    assert!(line.contains("비교 기회 없음"), "{line}");
    assert!(line.contains('…'), "{line}");
}
