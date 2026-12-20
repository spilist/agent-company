use super::{Result, limit_recovery};
use serde_json::Value;
use std::path::Path;

pub(super) fn peer_pre_take(
    seen: &Value,
    key_exists: bool,
    rested: bool,
    agent: Option<&super::overlord::Pane>,
) -> (bool, bool) {
    let pre_take = seen["sortie"]["id"].is_null()
        && seen["phase"] == "ready"
        && seen["routed"] == true
        && seen["taken"] == false
        && seen["reported"] == false
        && seen["retiring"] != true
        && key_exists
        && seen["provider_session"].is_string();
    let limit = pre_take
        && rested
        && agent
            .and_then(super::outcome::limit)
            .is_some_and(|limit| limit.kind == "free_limit");
    (pre_take, limit)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn peer_check(
    record: &Value,
    agent: Option<&super::overlord::Pane>,
    facts: &super::generated::Facts,
    seen: &Value,
    pre_take: bool,
    name: &str,
    token: &str,
    files: &Path,
    base: &str,
    endpoint: &str,
    key: &Path,
) -> Result<Option<String>> {
    if !seen["sortie"]["id"].is_null() || pre_take {
        let no_sortie = Value::Null;
        super::outcome::Check {
            record,
            agent,
            facts,
            assigned: seen["routed"].as_bool().unwrap_or(facts.assigned),
            registered: seen["provider_session"]
                .as_str()
                .filter(|_| seen["engine"] == record["agent"] || seen["engine"].is_null()),
            last: if pre_take {
                None
            } else {
                serde_json::from_value(seen["idle"].clone())?
            },
            sortie: if pre_take {
                &no_sortie
            } else {
                &seen["sortie"]
            },
            notice_seen: &|id| {
                Ok(super::reclaim::named(&seen["comments"], "id", &Value::from(id)).is_some())
            },
            name,
            token,
            files,
        }
        .sync(base, endpoint, key)
    } else {
        limit_recovery::cleanup(&limit_recovery::Context {
            name,
            token,
            files,
            endpoint,
            base,
            key,
        });
        Ok(None)
    }
}
