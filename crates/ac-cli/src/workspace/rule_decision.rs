use super::landing::oid as valid_commit;
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;
pub(super) const TABLE_HEADER: &str = "| 규칙 | 경우 | 전 | 후 |\n|---|---|---|---|\n";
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
            let cells = line.replace("\\|", "¦").replace('\\', "");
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

const UNAVAILABLE: &str = "이 설치 후보와 기준 커밋에 맞는 규칙 비교 자료가 없습니다.";

pub(super) fn shown(db: &Connection, thread: &str, options: &[String]) -> super::Result<String> {
    let mut heads = options
        .iter()
        .filter_map(|option| option.strip_prefix("Install "))
        .filter(|commit| valid_commit(commit));
    let Some(head) = heads.next() else {
        return Ok(String::new());
    };
    let unavailable = || UNAVAILABLE.to_owned();
    if heads.next().is_some() {
        return Ok(unavailable());
    }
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
    Ok(bound(&task, &check, head).unwrap_or(UNAVAILABLE).to_owned())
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
        table
            if (table.starts_with(TABLE_HEADER) || table.starts_with("※ "))
                && fits_phone(table) =>
        {
            Some(table)
        }
        _ => None,
    }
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
        assert_eq!(bound(&task, &check, &head), None);
        for (text, shown) in [
            ("※ 비교한 규칙 3개에서 바뀐 결과 없음\n".to_owned(), true),
            (table.repeat(4), false),
            ("truncated".to_owned(), false),
        ] {
            task["reports"][0]["evidence"][0]["observation"] = json!(text);
            let expected = shown.then_some(text.as_str());
            assert_eq!(bound(&task, &check, &head), expected);
        }
        task["reports"][0]["evidence"][0]["observation"] = json!("truncated");
        assert_eq!(bound(&task, &check, &head), None);
        task["reports"][0]["evidence"] = json!([evidence, evidence]);
        assert_eq!(bound(&task, &check, &head), None);
    }
}
