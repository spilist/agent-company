use super::support::{next_retro, standing_of};
use super::{Workspace, json, until};
use std::time::Duration;

#[test]
fn an_omitted_row_whose_id_appears_in_another_row_is_not_a_retro_look() {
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
    let mission = view["journal"]["missions"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let linked = |key: &str, title: &str| {
        w.apply(key,"commander",json!({"operation":"work","thread":thread,"basis":super::super::delegation::basis(&w,&thread),"mission":mission,"mission_revision":1,"title":title,"requirements":"Compare the next run","consumer":"commander","session":"worker-a"}))["result"]["object"].as_str().unwrap().to_owned()
    };
    let title = "가".repeat(36);
    let target = linked("zz-target", &title);
    let reference = linked("aa-mention", &format!("refer to {target} in the next post"));
    assert_eq!(target, "ws-zz-target");
    assert_eq!(reference, "ws-aa-mention");
    let accept = |key: &str, task: &str| {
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
    };
    accept("trial", &target);
    std::thread::sleep(Duration::from_millis(3));
    let mut accepted = vec![target.clone()];
    for i in 0..9 {
        let key = format!("a{i}");
        let task = linked(&key, &title);
        accept(&format!("{key}-done"), &task);
        accepted.push(task);
    }

    let first_look = next_retro(&mut w);
    assert!(
        first_look.contains(&format!("- {target} · ")),
        "{first_look}"
    );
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
    let first_id = latest(&w);
    assert!(listed(&w, &first_id).contains(&target));
    assert!(
        accepted
            .iter()
            .filter(|t| listed(&w, &first_id).contains(t))
            .count()
            >= 5,
        "{accepted:?} {:?}",
        listed(&w, &first_id)
    );

    let omitted = next_retro(&mut w);
    let second_id = latest(&w);
    assert!(omitted.contains("외 "), "{omitted}");
    assert!(omitted.contains(&format!("- {reference} · ")), "{omitted}");
    assert!(omitted.contains(&target), "{omitted}");
    assert!(!omitted.contains(&format!("\n- {target} · ")), "{omitted}");
    let second_listed = listed(&w, &second_id);
    assert!(second_listed.contains(&reference), "{second_listed:?}");
    assert!(!second_listed.contains(&target), "{second_listed:?}");

    std::thread::sleep(Duration::from_millis(3));
    w.apply(
        "effect-improved",
        "commander",
        json!({"operation":"comment","thread":target,"body":format!("ac:effect:improved {target} timing compared")}),
    );
    let standing = standing_of(&w, &target);
    assert!(standing.contains("비교 기회 없음"), "{standing}");
    assert!(!standing.contains("효과 확인"), "{standing}");
}
