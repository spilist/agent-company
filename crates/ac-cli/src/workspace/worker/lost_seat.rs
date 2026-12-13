use super::reclaim::named;
use serde_json::{Value, json};

/// The task is running under one other session, shown the same way by its conversation and its
/// current sortie, and `name` holds no session, grant or sortie of it. Anything less is unclear.
pub(super) fn lost_to_other(view: &Value, task: &Value, name: &str) -> bool {
    let Some(entry) = named(&view["journal"]["tasks"], "id", task) else {
        return false;
    };
    let holder = named(&view["threads"], "id", task).map(|thread| &thread["session"]);
    let sorties = entry["sorties"].as_array();
    let current = sorties.and_then(|list| list.iter().find(|s| s["id"] == entry["current_sortie"]));
    (entry["state"]["phase"] == json!("running") || entry["state"]["phase"] == json!("reported"))
        && holder.is_some_and(|h| h.is_string() && *h != json!(name))
        && current.is_some_and(|s| Some(&s["owner"]) == holder)
        && named(&view["sessions"], "id", &json!(name)).is_none()
        && named(&view["grants"], "id", &json!(format!("{name}-grant"))).is_none()
        && sorties.is_some_and(|list| list.iter().all(|s| s["owner"] != json!(name)))
}

/// A conversation that no longer names `name`: only a read that shows it may release the slot.
pub(super) fn route_left(view: &Value, thread: &str, name: &str) -> bool {
    named(&view["threads"], "id", &json!(thread)).is_some_and(|t| t["session"] != json!(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(phase: &str, holder: Value, owner: &str) -> Value {
        json!({"journal":{"tasks":[{"id":"t","state":{"phase":phase},"current_sortie":"s1","sorties":[{"id":"s1","owner":owner}]}]},
            "threads":[{"id":"t","session":holder}],"sessions":[],"grants":[]})
    }

    #[test]
    fn only_an_unambiguous_loss_with_nothing_registered_is_lost() {
        assert!(lost_to_other(
            &view("running", json!("main"), "main"),
            &json!("t"),
            "w"
        ));
        assert!(lost_to_other(
            &view("reported", json!("main"), "main"),
            &json!("t"),
            "w"
        ));
        assert!(!lost_to_other(
            &view("running", json!("main"), "other"),
            &json!("t"),
            "w"
        ));
        assert!(!lost_to_other(
            &view("running", json!(null), "main"),
            &json!("t"),
            "w"
        ));
        assert!(!lost_to_other(
            &view("ready", json!("main"), "main"),
            &json!("t"),
            "w"
        ));
        assert!(!lost_to_other(
            &view("running", json!("w"), "w"),
            &json!("t"),
            "w"
        ));
        let mut known = view("running", json!("main"), "main");
        known["sessions"] = json!([{"id":"w"}]);
        assert!(
            !lost_to_other(&known, &json!("t"), "w"),
            "a registered name stays"
        );
        let mut granted = view("running", json!("main"), "main");
        granted["grants"] = json!([{"id":"w-grant"}]);
        assert!(!lost_to_other(&granted, &json!("t"), "w"));
    }

    #[test]
    fn a_route_leaves_only_when_the_fresh_read_shows_another_holder() {
        let now = |session: Value| json!({"threads":[{"id":"t","session":session}]});
        assert!(route_left(&now(json!("main")), "t", "w"));
        assert!(route_left(&now(json!(null)), "t", "w"));
        assert!(!route_left(&now(json!("w")), "t", "w"));
        assert!(
            !route_left(&json!({}), "t", "w"),
            "an unreadable view keeps the slot"
        );
    }
}
