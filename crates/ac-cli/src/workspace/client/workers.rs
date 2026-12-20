use super::{Result, Value};

fn named(row: &Value) -> bool {
    row["id"].as_str().is_some_and(|id| !id.is_empty())
}

fn task(row: &Value) -> bool {
    let (Some(sorties), Some(reports)) = (row["sorties"].as_array(), row["reports"].as_array())
    else {
        return false;
    };
    let phase = &row["state"]["phase"];
    let current = &row["current_sortie"];
    let report = &row["latest_report"];
    named(row)
        && phase.is_string()
        && sorties
            .iter()
            .all(|s| named(s) && s["owner"].as_str().is_some_and(|id| !id.is_empty()))
        && (if current.is_null() {
            phase != "running"
        } else {
            sorties.iter().any(|s| s["id"] == *current)
        })
        && reports
            .iter()
            .all(|r| named(r) && r["actor"].is_string() && r["sortie"].is_string())
        && (report.is_null() || reports.iter().any(|r| r["id"] == *report))
}

pub(super) fn validate(value: &Value) -> Result<()> {
    let legacy = value.get("view").is_none() && value["comments"].is_array();
    let valid = |rows: &Value, test: fn(&Value) -> bool| {
        rows.as_array().is_some_and(|rows| rows.iter().all(test))
    };
    if (!legacy && value["view"] != "workers")
        || value.get("task").is_some()
        || !value["actor"].is_string()
        || !valid(&value["journal"]["tasks"], task)
        || !value["journal"]["missions"].is_array()
        || !value["conditions"].is_array()
        || !valid(&value["sessions"], |s| {
            named(s) && s["engine"].is_string() && s["provider_session"].is_string()
        })
        || !valid(&value["grants"], |g| {
            named(g)
                && g["session"].is_string()
                && g.get("revoked_at")
                    .is_some_and(|v| v.is_null() || v.is_string())
        })
        || !valid(&value["threads"], |t| {
            named(t)
                && t["generation"].is_u64()
                && t["target"].is_object()
                && t.get("session")
                    .is_some_and(|v| v.is_null() || v.is_string())
        })
    {
        return Err("Workspace response lacks worker supervision facts".into());
    }
    if legacy {
        static WARNED: std::sync::Once = std::sync::Once::new();
        WARNED.call_once(|| {
            eprintln!(
                "Workspace server predates the narrow worker read; reading the whole snapshot"
            );
        });
    }
    Ok(())
}
