//! The goal check follows a waiting task: no risk while its prerequisite is open, one notice once
//! the prerequisite's acceptance releases it and no member takes it, retired by the take.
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
    // Blocked for hours on an open prerequisite: the prerequisite's own row carries the risk.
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
    // Released just now: the hours it was blocked are not pickup delay.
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
    assert!(rows[0].1["next"].as_str().unwrap().contains("pickup"));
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
            .contains("released by its accepted prerequisites"),
        "{notice}"
    );
    w.apply("standing-b","commander",json!({"operation":"grant","session":"worker-b","scope":{"kind":"company"},"capabilities":["work"],"source":w.show()["comments"][0]["source"],"reason":"Standing member may take ready work."}));
    w.apply(
        "resume",
        "worker-b",
        json!({"operation":"take","task":p.draft,"expected":w.basis_for(&p.draft)}),
    );
    assert_eq!(main_pending(&w), before);
}
