use super::{Workspace, json, next_retro, standing_of, until};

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
    let long = "가".repeat(48);
    let target = linked("zz-target", &long);
    let reference = linked("aa-mention", &format!("refer to {target} in the next post"));
    assert_eq!(target, "ws-zz-target");
    assert_eq!(reference, "ws-aa-mention");
    for i in 0..14 {
        linked(&format!("f{i:02}"), &long);
    }
    w.apply(
        "trial",
        "worker-a",
        json!({"operation":"take","task":target,"expected":w.basis_for(&target)}),
    );
    w.apply(
        "trial-result",
        "worker-a",
        json!({"operation":"report","task":target,"expected":w.basis_for(&target),"sortie":"ws-trial","summary":"Measured","evidence":[{"reference":"run","observation":"Timing recorded"}]}),
    );
    w.apply(
        "accept",
        "commander",
        json!({"operation":"assess","task":target,"expected":w.basis_for(&target),"report":"ws-trial-result","verdict":"accept","summary":"Baseline recorded","evidence":[{"reference":"run","observation":"Counterexample: missing baseline.\nRuled out by both timings."}]}),
    );

    let first_look = next_retro(&mut w);
    assert!(
        first_look.contains(&format!("- {target} · ")),
        "{first_look}"
    );
    let omitted = next_retro(&mut w);
    assert!(omitted.contains("외 "), "{omitted}");
    assert!(omitted.contains(&reference), "{omitted}");
    assert!(omitted.contains(&target), "{omitted}");
    assert!(!omitted.contains(&format!("\n- {target} · ")), "{omitted}");
    let view = w.show();
    let latest = view["retro"]["latest"]["id"].as_str().unwrap().to_owned();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let listed: Vec<String> = db
        .prepare("SELECT task FROM workspace_retro_tasks WHERE retro=?1 ORDER BY task")
        .unwrap()
        .query_map([&latest], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(listed.contains(&reference), "{listed:?}");
    assert!(!listed.contains(&target), "{listed:?}");

    w.apply(
        "effect-improved",
        "commander",
        json!({"operation":"comment","thread":target,"body":format!("ac:effect:improved {target} timing compared")}),
    );
    let standing = standing_of(&w, &target);
    assert!(standing.contains("비교 기회 없음"), "{standing}");
    assert!(!standing.contains("효과 확인"), "{standing}");
}
