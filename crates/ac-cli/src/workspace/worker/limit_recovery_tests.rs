use super::*;

fn view() -> Value {
    json!({
        "journal": {"tasks": [{
            "id": "task", "state": {"phase": "running", "revision": 2, "generation": 1},
            "current_sortie": "sortie",
            "sorties": [{
                "id": "sortie", "owner": "w5",
                "basis": {"mission_revision": 1, "revision": 2, "generation": 1}
            }]
        }]},
        "threads": [{"id": "task", "target": {"kind": "task", "id": "task"}, "session": "w5"}],
        "grants": [{"id": "w5-grant", "revoked_at": null}]
    })
}

#[test]
fn authority_requires_the_same_live_task_take_route_and_grant() {
    assert_eq!(authorize(&view(), "task", Some("sortie"), "w5"), Ok(()));
    let mut changed = view();
    changed["journal"]["tasks"][0]["state"]["phase"] = json!("reported");
    assert_eq!(
        authorize(&changed, "task", Some("sortie"), "w5"),
        Err("the worker task or take changed before recovery")
    );
    let mut changed = view();
    changed["journal"]["tasks"][0]["current_sortie"] = json!("other");
    assert_eq!(
        authorize(&changed, "task", Some("sortie"), "w5"),
        Err("the worker task or take changed before recovery")
    );
    let mut changed = view();
    changed["journal"]["tasks"][0]["state"]["revision"] = json!(3);
    assert_eq!(
        authorize(&changed, "task", Some("sortie"), "w5"),
        Err("the worker task or take changed before recovery")
    );
    let mut changed = view();
    changed["journal"]["tasks"][0]["state"]["generation"] = json!(2);
    assert_eq!(
        authorize(&changed, "task", Some("sortie"), "w5"),
        Err("the worker task or take changed before recovery")
    );
    let mut changed = view();
    changed["journal"]["tasks"][0]["sorties"][0]["owner"] = json!("w6");
    assert_eq!(
        authorize(&changed, "task", Some("sortie"), "w5"),
        Err("the worker take owner changed before recovery")
    );
    let mut changed = view();
    changed["journal"]["tasks"][0]["sorties"] = json!([]);
    assert_eq!(
        authorize(&changed, "task", Some("sortie"), "w5"),
        Err("the worker take is no longer present")
    );
    let mut changed = view();
    changed["threads"][0]["session"] = json!("w6");
    assert_eq!(
        authorize(&changed, "task", Some("sortie"), "w5"),
        Err("the task route changed before recovery")
    );
    let mut changed = view();
    changed["grants"][0]["revoked_at"] = json!("2026-01-01T00:00:00Z");
    assert_eq!(
        authorize(&changed, "task", Some("sortie"), "w5"),
        Err("the worker grant was revoked before recovery")
    );
    let mut changed = view();
    changed["grants"] = json!([]);
    assert_eq!(
        authorize(&changed, "task", Some("sortie"), "w5"),
        Err("the worker grant is no longer present")
    );
    let mut pre = view();
    pre["journal"]["tasks"][0]["state"]["phase"] = json!("ready");
    pre["journal"]["tasks"][0]["current_sortie"] = Value::Null;
    assert_eq!(authorize(&pre, "task", None, "w5"), Ok(()));
    pre["journal"]["tasks"][0]["state"]["phase"] = json!("running");
    assert_eq!(
        authorize(&pre, "task", None, "w5"),
        Err("the worker task or take changed before recovery")
    );
    pre["journal"]["tasks"][0]["state"]["phase"] = json!("ready");
    pre["journal"]["tasks"][0]["current_sortie"] = json!("other");
    assert_eq!(
        authorize(&pre, "task", None, "w5"),
        Err("the worker task or take changed before recovery")
    );
}
