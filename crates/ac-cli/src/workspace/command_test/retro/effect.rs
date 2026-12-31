use super::super::conversation::binding;
use super::support::{accept, link, listed, mission, next_retro, row, setup, standing_of};
use super::{Workspace, json};
use std::time::Duration;

pub(super) fn claim(w: &Workspace, key: &str, actor: &str, task: &str, words: &str) {
    std::thread::sleep(Duration::from_millis(3));
    let (kind, evidence) = words.split_once(' ').unwrap();
    w.apply(
        key,
        actor,
        json!({"operation":"comment","thread":task,"body":format!("ac:effect:{kind} {task} {evidence}")}),
    );
}

fn accepted_for_main(w: &Workspace, thread: &str) -> String {
    w.apply(
        "register-c",
        "commander",
        json!({"operation":"register","session":"worker-c","engine":"codex","provider_session":"fixture-c","label":"worker-c"}),
    );
    w.issue_key("worker-c");
    let task = w.apply(
        "nudges",
        "commander",
        json!({"operation":"work","thread":thread,"basis":super::super::delegation::basis(w,thread),"mission":mission(w),"mission_revision":1,"title":"Fewer nudges","requirements":"Compare the next run","consumer":"worker-a","session":"worker-c"}),
    )["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        "grant-c",
        "commander",
        json!({"operation":"grant","session":"worker-c","scope":{"kind":"target","key":format!("task:{task}")},"capabilities":["work"],"source":source,"reason":"Fixture worker"}),
    );
    let taken = w.apply(
        "nudges-take",
        "worker-c",
        json!({"operation":"take","task":task,"expected":w.basis_for(&task)}),
    );
    w.apply(
        "nudges-result",
        "worker-c",
        json!({"operation":"report","task":task,"expected":w.basis_for(&task),"sortie":taken["result"]["key"],"summary":"Measured","evidence":[{"reference":"run","observation":"Counts recorded"}]}),
    );
    w.apply(
        "nudges-accept",
        "worker-a",
        json!({"operation":"assess","task":task,"expected":w.basis_for(&task),"report":"ws-nudges-result","verdict":"accept","summary":"Baseline recorded","evidence":[{"reference":"run","observation":"Counterexample: missing baseline.\nRuled out by both counts."}]}),
    );
    task
}

#[test]
fn a_retro_claim_uses_the_role_at_the_time_of_that_version() {
    let (mut w, thread) = setup();
    let task = accepted_for_main(&w, &thread);
    next_retro(&mut w);
    claim(
        &w,
        "before-grant",
        "worker-b",
        &task,
        "stopped before the grant",
    );
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        "officer",
        "commander",
        json!({"operation":"grant","session":"worker-b","scope":{"kind":"company"},
        "capabilities":["stand_in","work"],"source":source,"reason":"Test a later stand-in"}),
    );
    assert!(standing_of(&w, &task).ends_with("효과 미확인"));
    w.apply(
        "vacate",
        "commander",
        json!({"operation":"revoke_commission","commission":"commission","reason":"Test vacancy"}),
    );
    w.apply(
        "unlock",
        "commander",
        json!({"operation":"seat_loop","enabled":false,"skip":[],"expected":0,
        "stand_in_unlock":"officer","reason":"Trial"}),
    );
    assert!(standing_of(&w, &task).ends_with("효과 미확인"));
    let edit = |key: &str| {
        w.apply(
            key,
            "worker-b",
            json!({"operation":"amend","thread":task,
        "comment":"before-grant","body":format!("ac:effect:stopped {task} {key}")}),
        )
    };
    edit("on-duty");
    assert!(standing_of(&w, &task).contains("on-duty"));
    w.apply(
        "retire",
        "commander",
        json!({"operation":"revoke","grant":"officer","reason":"End trial"}),
    );
    assert!(standing_of(&w, &task).contains("on-duty"));
    edit("off-duty");
    assert!(standing_of(&w, &task).ends_with("효과 미확인"));
}

#[test]
fn an_improvement_survives_a_change_of_main() {
    let (mut w, thread) = setup();
    let task = accepted_for_main(&w, &thread);
    next_retro(&mut w);
    next_retro(&mut w);
    claim(&w, "worker-says", "worker-c", &task, "stopped my own word");
    claim(&w, "not-main-yet", "worker-b", &task, "stopped before main");
    assert!(standing_of(&w, &task).ends_with("효과 미확인"));
    accept(&w, "ws-seed-task", "unlinked");
    assert!(!standing_of(&w, "ws-seed-task").contains("효과"));
    claim(
        &w,
        "main-says",
        "worker-a",
        &task,
        "improved 9/12->1/10 nudges",
    );
    let settled = "Complete · 효과 확인 · 근거 9/12->1/10 nudges (worker-a)";
    assert_eq!(standing_of(&w, &task), settled);

    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    assert_eq!(standing_of(&w, &task), settled);
    next_retro(&mut w);
    assert!(!listed(&w).contains(&task));

    claim(&w, "next-main", "worker-b", &task, "recurred five again");
    assert!(standing_of(&w, &task).contains("재발 · 근거 five again (worker-b)"));
    w.apply("bind-a-again", "worker-a", binding(2, "worker-a"));
    assert!(standing_of(&w, &task).contains("재발 · 근거 five again (worker-b)"));
}

#[test]
fn an_accepted_task_stays_listed_until_its_effect_is_compared_or_no_longer_traced() {
    let (mut w, thread) = setup();
    let task = link(&w, &thread, &mission(&w), "weekly", "A weekly problem");
    claim(&w, "early", "commander", &task, "improved 9/12->1/10 runs");
    accept(&w, &task, "weekly-done");
    assert_eq!(standing_of(&w, &task), "Complete · 효과 미확인");
    claim(
        &w,
        "at-once",
        "commander",
        &task,
        "improved 9/12->1/10 runs",
    );
    assert!(standing_of(&w, &task).contains("비교 기회 없음"));
    let long = "k".repeat(96);
    let quit = link(&w, &thread, &mission(&w), &long, &"가".repeat(48));
    accept(&w, &quit, "quit-done");
    let words = format!("stopped {}", "근거".repeat(100));
    claim(&w, "quit", "commander", &quit, &words);
    let body = next_retro(&mut w);
    let line = row(&body, &quit);
    assert!(
        line.contains("추적 중단 · 근거 ") && line.contains('…'),
        "{line}"
    );
    assert!(line.len() < 384, "{line}");
    next_retro(&mut w);
    assert!(!listed(&w).contains(&quit));
    for (key, words, standing) in [
        (
            "words",
            "improved it feels better",
            "효과 미확인(횟수를 읽지 못함)",
        ),
        (
            "same-rate",
            "improved 9/10->8/10 runs",
            "효과 미확인(기회 또는 감소 부족)",
        ),
        ("not-yet", "not-yet no run since", "비교 기회 없음"),
        ("recurred", "recurred three this week", "재발"),
    ] {
        claim(&w, key, "commander", &task, words);
        claim(
            &w,
            &format!("{key}-self"),
            "worker-a",
            &task,
            "stopped done by me",
        );
        let shown = format!(
            "{standing} · 근거 {} (commander)",
            words.split_once(' ').unwrap().1
        );
        assert_eq!(standing_of(&w, &task), format!("Complete · {shown}"));
        let body = next_retro(&mut w);
        assert!(row(&body, &task).contains(&shown), "{body}");
    }
    let latest = w.show()["retro"]["latest"]["thread"].clone();
    w.apply(
        "gone",
        "commander",
        json!({"operation":"comment","thread":latest,"body":format!("ac:effect:stopped {task} no longer needed")}),
    );
    assert_eq!(
        standing_of(&w, &task),
        "Complete · 추적 중단 · 근거 no longer needed (commander)"
    );
    next_retro(&mut w);
    assert!(!listed(&w).contains(&task));

    let corrected = format!("ac:effect:improved {task} 4/28->0/28 days");
    w.apply(
        "correct",
        "commander",
        json!({"operation":"amend","thread":task,"comment":"recurred","body":corrected}),
    );
    assert!(standing_of(&w, &task).contains("효과 확인 · 근거 4/28->0/28 days"));
    next_retro(&mut w);
    assert!(!listed(&w).contains(&task));

    w.stop();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let tied = db.execute(
        "UPDATE workspace_retros SET created_at=(SELECT json_extract(document,'$.assessments[0].recorded_at') FROM tasks WHERE id=?1)",
        [&task],
    );
    assert!(tied.unwrap() > 2);
    drop(db);
    w.start();
    assert!(standing_of(&w, &task).contains("비교 기회 없음"));
}

#[test]
fn acceptances_a_retro_consumed_before_the_upgrade_leave_room_for_open_work() {
    let (mut w, thread) = setup();
    let goal = mission(&w);
    let old = link(&w, &thread, &goal, "old", "Accepted long ago");
    let open = link(&w, &thread, &goal, "open", "Still open");
    accept(&w, &old, "old-done");
    next_retro(&mut w);
    let unseen = link(&w, &thread, &goal, "unseen", "Accepted since that retro");
    accept(&w, &unseen, "unseen-done");
    w.stop();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch(
        "DROP TABLE mission_outcomes;
         DELETE FROM workspace_settings WHERE key='retro_effect_sequence';
         PRAGMA user_version=28;",
    )
    .unwrap();
    drop(db);
    w.start();
    assert_eq!(standing_of(&w, &old), "Complete");
    assert_eq!(standing_of(&w, &unseen), "Complete · 효과 미확인");
    next_retro(&mut w);
    let rows = listed(&w);
    assert!(!rows.contains(&old), "{rows:?}");
    assert!(rows.contains(&open) && rows.contains(&unseen), "{rows:?}");

    claim(
        &w,
        "came-back",
        "commander",
        &old,
        "recurred three this week",
    );
    assert!(standing_of(&w, &old).contains("재발"));
    next_retro(&mut w);
    assert!(listed(&w).contains(&old));
}
