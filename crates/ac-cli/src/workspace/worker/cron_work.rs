use serde_json::Value;

pub(super) fn stopped(board: &Value) -> Vec<(String, String)> {
    let Some(actor) = board["actor"].as_str() else {
        return Vec::new();
    };
    board["journal"]["tasks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|task| {
            let phase = task["state"]["phase"].as_str()?;
            if phase != "running" && phase != "waiting" {
                return None;
            }
            let id = task["id"].as_str()?;
            let sortie = task["current_sortie"].as_str()?;
            if !task["sorties"]
                .as_array()?
                .iter()
                .any(|s| s["id"] == sortie && s["owner"] == actor)
            {
                return None;
            }
            let threads: Vec<&str> = board["threads"]
                .as_array()?
                .iter()
                .filter(|t| {
                    t["target"]["kind"] == "task"
                        && t["target"]["id"] == id
                        && t["session"] == actor
                })
                .filter_map(|t| t["id"].as_str())
                .collect();
            if threads.is_empty() {
                return None;
            }
            if phase == "waiting"
                && !board["comments"].as_array()?.iter().any(|c| {
                    c["thread"].as_str().is_some_and(|t| threads.contains(&t))
                        && c["actor"] != actor
                        && c["acknowledged_by"]
                            .as_array()
                            .is_some_and(|seen| !seen.iter().any(|s| s == actor))
                })
            {
                return None;
            }
            Some((id.to_owned(), sortie.to_owned()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_owned_current_running_or_newly_corrected_waiting_work_resumes() {
        let mut b = json!({"actor":"cron","journal":{"tasks":[
            {"id":"r","state":{"phase":"running"},"current_sortie":"s","sorties":[{"id":"s","owner":"cron"}]},
            {"id":"w","state":{"phase":"waiting"},"current_sortie":"t","sorties":[{"id":"t","owner":"cron"}]},
            {"id":"other","state":{"phase":"running"},"current_sortie":"u","sorties":[{"id":"u","owner":"other"}]}
        ]},"threads":[{"id":"tr","target":{"kind":"task","id":"r"},"session":"cron"},{"id":"tw","target":{"kind":"task","id":"w"},"session":"cron"}],"comments":[{"thread":"tw","actor":"main","acknowledged_by":["cron"]}]});
        assert_eq!(stopped(&b), [("r".into(), "s".into())]);
        b["comments"][0]["acknowledged_by"] = json!([]);
        assert_eq!(
            stopped(&b),
            [("r".into(), "s".into()), ("w".into(), "t".into())]
        );
        b["threads"][0]["session"] = json!("other");
        assert_eq!(stopped(&b), [("w".into(), "t".into())]);
    }
}
