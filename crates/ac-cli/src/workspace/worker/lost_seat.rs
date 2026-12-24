use super::reclaim::named;
use serde_json::{Value, json};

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
