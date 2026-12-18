use crate::workspace::delivery::overlord;
use serde_json::Value;

pub(super) fn old_owner(task: &Value) -> Option<String> {
    let phase = task["state"]["phase"].as_str()?;
    let current = || {
        let id = task["current_sortie"].as_str()?;
        task["sorties"]
            .as_array()?
            .iter()
            .find(|s| s["id"] == id)
            .and_then(|s| s["owner"].as_str())
            .map(str::to_owned)
    };
    let report = || {
        let id = task["latest_report"].as_str()?;
        task["reports"]
            .as_array()?
            .iter()
            .find(|r| r["id"] == id)
            .and_then(|r| r["actor"].as_str())
            .map(str::to_owned)
    };
    match phase {
        "reported" => report().or_else(current),
        "waiting" => current().or_else(report),
        _ => None,
    }
}

pub(super) fn undeliverable(
    view: &Value,
    owner: &str,
    caps: Option<&Value>,
    panes: Option<&[overlord::Pane]>,
) -> bool {
    let Some(session) = view["sessions"]
        .as_array()
        .and_then(|list| list.iter().find(|s| s["id"] == owner))
    else {
        return false;
    };
    let engine = session["engine"].as_str().unwrap_or_default();
    if caps.and_then(|caps| overlord::delivers(caps, engine)) == Some(false) {
        return true;
    }
    let provider = session["provider_session"].as_str().unwrap_or_default();
    panes.is_some_and(|panes| {
        panes.iter().any(|pane| {
            pane.session_id.as_deref() == Some(provider) && pane.delivery.as_deref() == Some("none")
        })
    })
}

#[cfg(test)]
mod tests {
    use super::undeliverable;
    use serde_json::json;

    fn pane(delivery: serde_json::Value) -> crate::workspace::delivery::overlord::Pane {
        serde_json::from_value(json!({
            "pane":"%1","state":"idle","state_approx":false,"pending_questions":0,
            "session_id":"p","delivery":delivery
        }))
        .unwrap()
    }

    #[test]
    fn only_confirmed_undeliverable_evidence_replaces_a_holder() {
        let view = json!({"sessions":[{"id":"old","engine":"opencode","provider_session":"p"}]});
        let caps = json!({"delivery":["opencode"]});
        assert!(!undeliverable(&view, "old", Some(&caps), Some(&[])));
        assert!(!undeliverable(&view, "old", Some(&caps), None));
        assert!(!undeliverable(
            &view,
            "old",
            Some(&caps),
            Some(&[pane(json!(null))])
        ));
        assert!(!undeliverable(
            &view,
            "old",
            Some(&caps),
            Some(&[pane(json!("unknown"))])
        ));
        assert!(undeliverable(
            &view,
            "old",
            Some(&caps),
            Some(&[pane(json!("none"))])
        ));
        let missing = json!({"delivery":[]});
        assert!(undeliverable(&view, "old", Some(&missing), None));
    }
}
