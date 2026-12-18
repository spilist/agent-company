//! Which old holder of a waiting or reported task is unreachable by ac messages and so must
//! not block a repair successor in `resume` or its launch lock.

use crate::workspace::delivery::overlord;
use serde_json::Value;

/// The owner whose sortie or report is being waited on or repaired.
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

/// A holder is unreachable when its registered workspace session says so through Overlord's
/// advertised CLI list, or its concrete pane reports no delivery channel. Missing evidence is
/// not an excuse to replace it.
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
