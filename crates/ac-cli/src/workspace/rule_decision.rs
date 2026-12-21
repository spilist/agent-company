use super::landing::oid as valid_commit;
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;
pub(super) fn has_install_option(options: &[String]) -> bool {
    options
        .iter()
        .filter_map(|option| option.strip_prefix("Install "))
        .any(valid_commit)
}

pub(super) fn install_commit(options: &[String]) -> super::Result<Option<&str>> {
    let mut found = options
        .iter()
        .filter_map(|option| option.strip_prefix("Install "))
        .filter(|commit| valid_commit(commit));
    let commit = found.next();
    if found.next().is_some() {
        return Err("An installation question can name only one installed commit".into());
    }
    Ok(commit)
}

const UNAVAILABLE: &str = "이 설치 후보와 기준 커밋에 맞는 규칙 비교 자료가 없습니다.";

pub(super) fn prepare(
    db: &Connection,
    thread: &str,
    options: &[String],
) -> super::Result<Option<String>> {
    let Some(head) = install_commit(options)? else {
        return Ok(None);
    };
    let unavailable = || Some(UNAVAILABLE.to_owned());
    let super::types::Target::Task { id } = super::threads::target(db, thread)? else {
        return Ok(unavailable());
    };
    if !db.table_exists(None, "landing_checks")? || !db.table_exists(None, "landing_progress")? {
        return Ok(unavailable());
    }
    let row = db
        .query_row(
            "SELECT t.document,l.snapshot FROM tasks t
 JOIN landing_progress p ON p.task=t.id AND p.status='active'
 JOIN landing_checks l ON l.report=p.report
 WHERE t.id=?1 AND json_extract(t.document,'$.latest_report')=p.report
 AND json_extract(t.document,'$.state.phase')='reported'",
            [id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()?;
    let Some((task, check)) = row else {
        return Ok(unavailable());
    };
    let task: Value = serde_json::from_str(&task)?;
    let check: Value = serde_json::from_str(&check)?;
    Ok(Some(
        bound(&task, &check, head).unwrap_or(UNAVAILABLE).to_owned(),
    ))
}

fn bound<'a>(task: &'a Value, check: &Value, head: &str) -> Option<&'a str> {
    let base = check["base"].as_str().filter(|s| valid_commit(s))?;
    if check["head"] != head || check["ready"] != false {
        return None;
    }
    let report = task["reports"].as_array()?.last()?;
    if report["id"] != task["latest_report"] || report["outcome"] != "delivered" {
        return None;
    }
    let mut rows = report["evidence"].as_array()?.iter().filter(|e| {
        e["reference"]
            .as_str()
            .is_some_and(|r| r.starts_with("ac:rule-changes:"))
    });
    let row = rows.next()?;
    if rows.next().is_some() || row["reference"] != format!("ac:rule-changes:{base}:{head}") {
        return None;
    }
    match row["observation"].as_str()? {
        "unchanged" => Some(""),
        table
            if table.len() <= 65536
                && table.starts_with("| 규칙 | 경우 | 전 | 후 |\n|---|---|---|---|\n") =>
        {
            Some(table)
        }
        _ => None,
    }
}
pub(super) fn verify(
    db: &Connection,
    thread: &str,
    options: &[String],
    supplied: Option<&str>,
) -> super::Result<String> {
    if let Some(expected) = prepare(db, thread, options)? {
        if supplied.is_some_and(|s| !s.is_empty() && s != expected) {
            return Err("The supplied rule changes do not match the offered commit".into());
        }
        return Ok(expected);
    }
    let text = supplied.unwrap_or_default();
    if text.len() > 65536 {
        return Err("Question rule changes must contain at most 65536 bytes".into());
    }
    Ok(text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn installation_requires_one_current_report_and_pair() {
        let head = "a".repeat(40);
        let base = "b".repeat(40);
        let check = json!({"head":head,"base":base,"ready":false});
        let table = include_str!("../../../../web/tests/fixtures/judge-rule-changes.txt");
        let evidence =
            json!({"reference":format!("ac:rule-changes:{base}:{head}"),"observation":table});
        let mut task = json!({"latest_report":"r","reports":[{"id":"r","outcome":"delivered","evidence":[evidence]}]});
        assert_eq!(bound(&task, &check, &head), Some(table));
        assert_eq!(bound(&task, &check, &base), None);
        let mut advanced = check.clone();
        advanced["base"] = json!("c".repeat(40));
        assert_eq!(bound(&task, &advanced, &head), None);
        task["latest_report"] = json!("other");
        assert_eq!(bound(&task, &check, &head), None);
        task["latest_report"] = json!("r");
        task["reports"][0]["evidence"][0]["observation"] = json!("unchanged");
        assert_eq!(bound(&task, &check, &head), Some(""));
        task["reports"][0]["evidence"][0]["observation"] = json!("truncated");
        assert_eq!(bound(&task, &check, &head), None);
        task["reports"][0]["evidence"] = json!([evidence, evidence]);
        assert_eq!(bound(&task, &check, &head), None);
    }

    #[test]
    fn server_installation_evidence_has_no_sampler_or_executor() {
        let decision = include_str!("rule_decision.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        let server = include_str!("server.rs")
            .split("async fn prepare_rule_changes(")
            .nth(1)
            .unwrap()
            .split("async fn source_observation")
            .next()
            .unwrap();
        for source in [decision, server, include_str!("conversation.rs")] {
            for forbidden in [
                "rule_changes::",
                "Command::new",
                "process::",
                "sampling::",
                "worktree(",
                "serial::integrate",
            ] {
                assert!(!source.contains(forbidden), "{forbidden}");
            }
        }
    }
}
