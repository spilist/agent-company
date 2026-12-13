use crate::workspace::task_time::timestamp;
use serde_json::{Value, json};
use time::OffsetDateTime;

fn row<'a>(view: &'a Value, acting: Option<&'a str>, subject: &'a str) -> Option<&'a Value> {
    view["conditions"]
        .as_array()?
        .iter()
        .find(|c| c["session"] == json!(acting) && c["subject"].as_str() == Some(subject))
}
pub fn has_row(view: &Value, acting: Option<&str>, subject: &str) -> bool {
    row(view, acting, subject).is_some()
}
pub fn fresh_row(view: &Value, acting: Option<&str>, subject: &str, summary: &str) -> bool {
    let Some(c) = row(view, acting, subject) else {
        return false;
    };
    if c["summary"].as_str() != Some(summary) {
        return false;
    }
    if c["stale"].as_bool() != Some(false) {
        return false;
    }
    let Some(valid) = c["valid_seconds"].as_u64() else {
        return false;
    };
    if valid == 0 {
        return false;
    }
    let Some(observed) = c["observed_at"].as_str().and_then(timestamp) else {
        return false;
    };
    let now = OffsetDateTime::now_utc();
    if observed > now {
        return false;
    }
    let age = (now - observed).whole_seconds();
    age * 2 < valid as i64
}
#[cfg(test)]
mod tests {
    use super::{fresh_row, has_row};
    use serde_json::json;
    use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};
    fn stamped(secs_ago: i64) -> String {
        (OffsetDateTime::now_utc() - Duration::seconds(secs_ago))
            .format(&Rfc3339)
            .unwrap()
    }
    fn view(summary: &str, valid: u64, ago: i64, stale: bool) -> serde_json::Value {
        json!({"conditions":[{"session":"w5","subject":"Worker w5 exit blocked","summary":summary,"stale":stale,"valid_seconds":valid,"observed_at":stamped(ago)}]})
    }
    #[test]
    fn boundary() {
        assert!(fresh_row(
            &view("a", 3600, 1, false),
            Some("w5"),
            "Worker w5 exit blocked",
            "a"
        ));
        assert!(fresh_row(
            &view("a", 3600, 1799, false),
            Some("w5"),
            "Worker w5 exit blocked",
            "a"
        ));
        assert!(!fresh_row(
            &view("a", 3600, 1800, false),
            Some("w5"),
            "Worker w5 exit blocked",
            "a"
        ));
        assert!(!fresh_row(
            &view("a", 3600, 1801, false),
            Some("w5"),
            "Worker w5 exit blocked",
            "a"
        ));
        assert!(!fresh_row(
            &view("b", 3600, 1, false),
            Some("w5"),
            "Worker w5 exit blocked",
            "a"
        ));
        assert!(!fresh_row(
            &view("a", 3600, 1, true),
            Some("w5"),
            "Worker w5 exit blocked",
            "a"
        ));
        assert!(!fresh_row(
            &view("a", 0, 1, false),
            Some("w5"),
            "Worker w5 exit blocked",
            "a"
        ));
        assert!(has_row(
            &view("a", 3600, 1, false),
            Some("w5"),
            "Worker w5 exit blocked"
        ));
        assert!(!has_row(&view("a", 3600, 1, false), Some("w5"), "other"));
    }
}
