use super::super::resume_after::{accept, pair, wait};
use super::*;

#[test]
fn premortem_flags_a_released_wait_nobody_takes_and_retires_it_on_take() {
    let mut w = Workspace::new();
    let p = pair(&w);
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    until("premortem registration", || {
        db.prepare("SELECT 1 FROM workspace_schedules WHERE device='goal-premortem'")
            .unwrap()
            .exists([])
            .unwrap()
            .then_some(())
    });
    w.apply(
        "draft-wait",
        "worker-a",
        wait(&w, &p.draft, &p.draft_sortie, json!([p.composer]), false),
    );
    db.execute("UPDATE tasks SET document=json_set(document,'$.reports[#-1].recorded_at',strftime('%Y-%m-%dT%H:%M:%fZ','now','-5 hours')) WHERE id=?1", [&p.draft]).unwrap();
    let blocked = sample(&mut w, 1);
    let open = &blocked["goals"]
        .as_object()
        .unwrap()
        .values()
        .next()
        .unwrap()["open"][&p.draft];
    assert_eq!(
        open["standing"],
        format!("Waits for {} · Running", p.composer)
    );
    let resumable = |sample: &Value| {
        sample["checks"]
            .as_object()
            .unwrap()
            .iter()
            .filter(|(key, _)| key.starts_with("resume-"))
            .map(|(key, row)| (key.clone(), row.clone()))
            .collect::<Vec<_>>()
    };
    assert!(resumable(&blocked).is_empty());
    accept(&w, &p.composer, &p.composer_sortie, "composer-done");
    let fresh = sample(&mut w, 2);
    let rows = resumable(&fresh);
    assert_eq!(rows.len(), 1, "{fresh}");
    assert_eq!(rows[0].1["resumable"], "ws-draft-wait");
    assert_ne!(rows[0].1["state"], "outstanding", "{}", rows[0].1);
    let before = main_pending(&w);
    db.execute("UPDATE tasks SET document=json_set(document,'$.assessments[#-1].recorded_at',strftime('%Y-%m-%dT%H:%M:%fZ','now','-4 hours')) WHERE id=?1", [&p.composer]).unwrap();
    let late = sample(&mut w, 3);
    let rows = resumable(&late);
    assert_eq!(rows[0].1["state"], "outstanding", "{}", rows[0].1);
    assert_eq!(
        rows[0].1["next"],
        "Prerequisites accepted · any member resumes it"
    );
    assert_eq!(main_pending(&w), before + 1);
    let notice = w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == format!("premortem-{}", rows[0].0))
        .unwrap()
        .clone();
    assert!(
        notice["body"]
            .as_str()
            .unwrap()
            .contains("released by accepted prerequisites"),
        "{notice}"
    );
    let side = w.apply("side","commander",json!({"operation":"discuss","target":{"kind":"task","id":p.draft},"body":"Is the draft scope still right?","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    w.apply("side-ask", "commander", question(&w, &side, "worker-a"));
    assert_eq!(
        main_pending(&w),
        before,
        "a decision on another conversation about the task holds its pickup"
    );
    w.apply("side-answer","worker-a",json!({"operation":"answer","thread":side,"question":"side-ask","basis":thread(&w,&side)["basis"],"body":"Installation"}));
    assert_eq!(main_pending(&w), before + 1);
    w.apply("standing-b","commander",json!({"operation":"grant","session":"worker-b","scope":{"kind":"company"},"capabilities":["work"],"source":w.show()["comments"][0]["source"],"reason":"Standing member may take ready work."}));
    w.apply(
        "resume",
        "worker-b",
        json!({"operation":"take","task":p.draft,"expected":w.basis_for(&p.draft)}),
    );
    assert_eq!(main_pending(&w), before);
    w.apply("revise","commander",json!({"operation":"revise","task":p.draft,"expected":w.basis_for(&p.draft),"title":"Draft","requirements":"1. Check it","consumer":"commander","reason":"Changed"}));
    let view = w.show();
    let mut tasks = view["journal"]["tasks"].as_array().unwrap().iter();
    let kept = &tasks.find(|t| t["id"] == p.draft).unwrap()["reports"][0]["after"];
    assert_eq!(kept[0]["task"], p.composer);
    let mut entries = view["journal"]["entries"].as_array().unwrap().iter();
    let command = |e: &Value| e["request"]["command"].clone();
    let wait = entries.find(|e| command(e)["operation"] == "wait").unwrap();
    assert_eq!(command(wait)["after"], json!([p.composer]));
}
