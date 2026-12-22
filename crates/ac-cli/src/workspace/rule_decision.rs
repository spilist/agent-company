use super::landing::oid as valid_commit;
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;
pub(super) const TABLE_HEADER: &str = "| 규칙 | 경우 | 전 | 후 |\n|---|---|---|---|\n";
pub(super) const NO_RULES: &str = "※ 규칙 파일이 바뀌지 않아 비교할 규칙이 없음";
pub(super) const WHOLE_TABLE: &str = "\n## Whole table\n\n";
const PHONE_HEIGHT: usize = 264;
const COLUMNS: [usize; 4] = [56, 94, 56, 56];
const NOTICE_COLUMN: usize = 312;

pub(super) fn fits_phone(text: &str) -> bool {
    let height = text
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with("|---"))
        .map(|line| {
            if !line.starts_with('|') {
                return 17 * wrapped(line, NOTICE_COLUMN) + 6;
            }
            let cells = line.replace("**", "").replace("\\|", "¦").replace('\\', "");
            let cells = cells.trim_matches('|').split('|');
            let lines = cells
                .zip(COLUMNS)
                .map(|(cell, column)| wrapped(cell, column))
                .max();
            17 * lines.unwrap_or(1) + 8
        })
        .sum::<usize>();
    height <= PHONE_HEIGHT
}

pub(super) fn width(text: &str) -> usize {
    text.chars()
        .map(|char| match char {
            ' ' | '.' | ',' | ':' | '·' | '|' => 4,
            _ if wide(char) => 11,
            _ => 7,
        })
        .sum()
}

fn wide(char: char) -> bool {
    char >= '\u{1100}'
}

fn wrapped(text: &str, column: usize) -> usize {
    let (mut lines, mut used) = (1, 0);
    for word in text.split_whitespace() {
        for part in word.split_inclusive(wide) {
            let part = width(part);
            if used > 0 && used + part > column {
                (lines, used) = (lines + 1, 0);
            }
            used += part;
            lines += (used - 1) / column;
            used = (used - 1) % column + 1;
        }
        used += width(" ");
    }
    lines
}

pub(super) fn split_rule_changes(text: &str) -> (&str, Option<&str>) {
    match text.split_once(WHOLE_TABLE) {
        Some((short, whole)) => (short, Some(whole)),
        None => (text, None),
    }
}

fn missing(what: &str) -> String {
    format!("No rule comparison for this install: {what}.")
}

pub(super) fn shown(db: &Connection, thread: &str, options: &[String]) -> super::Result<String> {
    let mut heads = options
        .iter()
        .filter_map(|option| option.strip_prefix("Install "))
        .filter(|commit| valid_commit(commit));
    let Some(head) = heads.next() else {
        return Ok(String::new());
    };
    if heads.next().is_some() {
        return Ok(missing("the question offers more than one commit"));
    }
    let super::types::Target::Task { id } = super::threads::target(db, thread)? else {
        return Ok(missing("this conversation is not a task's"));
    };
    let task = db
        .query_row("SELECT document FROM tasks WHERE id=?1", [&id], |r| {
            r.get::<_, String>(0)
        })
        .optional()?;
    let Some(task) = task else {
        return Ok(missing("the task has no record"));
    };
    let task: Value = serde_json::from_str(&task)?;
    let tables =
        db.table_exists(None, "landing_checks")? && db.table_exists(None, "landing_progress")?;
    let check = if tables {
        db.query_row(
            "SELECT l.snapshot FROM landing_progress p JOIN landing_checks l ON l.report=p.report
 WHERE p.task=?1 AND p.status='active' AND p.report=?2",
            [&id, task["latest_report"].as_str().unwrap_or_default()],
            |r| r.get::<_, String>(0),
        )
        .optional()?
    } else {
        None
    };
    let check: Option<Value> = check.map(|c| serde_json::from_str(&c)).transpose()?;
    Ok(bound(&task, check.as_ref(), head))
}

fn bound(task: &Value, check: Option<&Value>, head: &str) -> String {
    let report = task["reports"]
        .as_array()
        .and_then(|reports| reports.last());
    let delivered = report.filter(|report| {
        task["state"]["phase"] == "reported"
            && report["id"] == task["latest_report"]
            && report["outcome"] == "delivered"
    });
    let Some(report) = delivered else {
        return missing("the task has no delivered report waiting to land");
    };
    let mut rows = (report["evidence"].as_array().into_iter().flatten()).filter_map(|e| {
        let pair = e["reference"].as_str()?.strip_prefix("ac:rule-changes:")?;
        Some((pair, e["observation"].as_str()?))
    });
    let (Some((pair, table)), None) = (rows.next(), rows.next()) else {
        return missing("the latest report does not carry one `ac:rule-changes` row");
    };
    let mut pair = pair.split(':');
    let (was, now, made) = (pair.next(), pair.next(), pair.next());
    if made.is_none() || made != report["commit"].as_str() {
        return missing("the `ac:rule-changes` row does not name the report's commit");
    }
    let Some(check) = check.filter(|c| c["head"] == head && c["ready"] == false) else {
        return missing("there is no pending landing check of this commit");
    };
    let phone = table.split(WHOLE_TABLE).next().unwrap_or_default();
    if !(phone.starts_with(TABLE_HEADER) || phone.starts_with("※ ")) || !fits_phone(phone) {
        return missing("the report's `ac:rule-changes` row is not a phone-size table");
    }
    let base = check["base"].as_str().unwrap_or_default();
    match (was, now) {
        (Some(was), Some(now)) if was == base && now == head && table.trim() == NO_RULES => {
            String::new()
        }
        (Some(was), Some(now)) if was == base && now == head => table.to_owned(),
        (Some(was), Some(_)) if valid_commit(was) && valid_commit(base) && was != base => format!(
            "Compared on base `{}`; this install is on base `{}`, so rules changed on main between them are not shown.\n\n{table}",
            &was[..8],
            &base[..8]
        ),
        _ => missing("the report's `ac:rule-changes` row names another commit"),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_missing_untouched_and_older_base_comparison_each_look_different() {
        let head = "a".repeat(40);
        let base = "b".repeat(40);
        let check = json!({"head":head,"base":base,"ready":false});
        let table = include_str!("../../../../web/tests/fixtures/judge-rule-changes.txt");
        let commit = "d".repeat(40);
        let evidence = json!({"reference":format!("ac:rule-changes:{base}:{head}:{commit}"),
            "observation":table});
        let mut task = json!({"state":{"phase":"reported"},"latest_report":"r",
            "reports":[{"id":"r","outcome":"delivered","commit":commit,"evidence":[evidence]}]});
        assert_eq!(bound(&task, Some(&check), &head), table);
        let says = |shown: String, what: &str| {
            assert!(shown.starts_with("No rule comparison"), "{shown}");
            assert!(shown.contains(what), "{shown}");
        };
        says(bound(&task, None, &head), "landing check");
        says(bound(&task, Some(&check), &base), "landing check");
        let mut advanced = check.clone();
        advanced["base"] = json!("c".repeat(40));
        let older = bound(&task, Some(&advanced), &head);
        assert!(
            older.starts_with("Compared on base `bbbbbbbb`; this install is on base `cccccccc`")
        );
        assert!(older.ends_with(table), "{older}");
        let set = |task: &mut Value, text: &str| {
            task["reports"][0]["evidence"][0]["observation"] = json!(text);
        };
        let mut carried = task.clone();
        carried["reports"][0]["commit"] = json!("e".repeat(40));
        for text in [NO_RULES, table] {
            set(&mut carried, text);
            says(bound(&carried, Some(&check), &head), "report's commit");
        }
        set(&mut task, &format!("{NO_RULES}\n"));
        says(bound(&task, None, &head), "landing check");
        assert_eq!(bound(&task, Some(&check), &head), "");
        assert!(bound(&task, Some(&advanced), &head).starts_with("Compared on"));
        let unchanged = "※ 비교한 규칙 3개에서 바뀐 결과 없음\n";
        set(&mut task, unchanged);
        assert_eq!(bound(&task, Some(&check), &head), unchanged);
        let whole = format!("{table}{WHOLE_TABLE}{}", table.repeat(4));
        set(&mut task, &whole);
        assert_eq!(bound(&task, Some(&check), &head), whole);
        for text in [table.repeat(4), "truncated".to_owned()] {
            set(&mut task, &text);
            says(bound(&task, Some(&check), &head), "phone-size table");
        }
        task["reports"][0]["evidence"] = json!([evidence, evidence]);
        says(bound(&task, Some(&check), &head), "`ac:rule-changes` row");
        task["latest_report"] = json!("other");
        says(bound(&task, Some(&check), &head), "delivered report");
    }
}
