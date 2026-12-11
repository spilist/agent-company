use serde_json::{Value, json};
use std::time::{SystemTime, UNIX_EPOCH};
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}
fn num(s: &str, a: usize, n: usize) -> Option<i64> {
    s.get(a..a + n)?.parse::<i64>().ok()
}
fn parse_at(s: &str) -> Option<i64> {
    let t = s.strip_suffix('Z').unwrap_or(s);
    let (date, time) = t.split_once('T')?;
    let y = num(date, 0, 4)?;
    if date.as_bytes().get(4)? != &b'-' {
        return None;
    }
    let m = num(date, 5, 2)?;
    let d = num(date, 8, 2)?;
    let (hms, frac) = match time.split_once('.') {
        Some((h, f)) => (h, f),
        None => (time, ""),
    };
    let h = num(hms, 0, 2)?;
    if hms.as_bytes().get(2)? != &b':' {
        return None;
    }
    let mi = num(hms, 3, 2)?;
    let se = num(hms, 6, 2)?;
    if !((1..=12).contains(&m)
        && (1..=31).contains(&d)
        && (0..=23).contains(&h)
        && (0..=59).contains(&mi)
        && (0..=59).contains(&se))
    {
        return None;
    }
    let frac_ms = if frac.is_empty() {
        0
    } else {
        let v: String = frac.chars().take_while(|c| c.is_ascii_digit()).collect();
        if v.is_empty() {
            return None;
        }
        let mut v = v.clone();
        while v.len() < 3 {
            v.push('0');
        }
        v.truncate(3);
        v.parse::<i64>().ok()?
    };
    Some(((days(y, m, d) * 24 + h) * 3600 + mi * 60 + se) * 1000 + frac_ms)
}
fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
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
    let Some(observed) = c["observed_at"].as_str().and_then(parse_at) else {
        return false;
    };
    let now = now_ms();
    if observed > now {
        return false;
    }
    let age = (now - observed) / 1000;
    age * 2 < valid as i64
}
#[cfg(test)]
mod tests {
    use super::{fresh_row, has_row, parse_at};
    use serde_json::json;
    fn stamped(secs_ago: i64) -> String {
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64
            - secs_ago * 1000;
        let s = (ms / 1000).max(0);
        let y = (s * 1000) / 86400000;
        let _ = y;
        let days = s.div_euclid(86400);
        let secs = s.rem_euclid(86400);
        let h = secs / 3600;
        let mi = (secs % 3600) / 60;
        let se = secs % 60;
        let msec = ms.rem_euclid(1000);
        let (y, m, d) = {
            let z = days + 719468;
            let era = if z >= 0 { z } else { z - 146096 } / 146097;
            let doe = z - era * 146097;
            let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
            let y = yoe + era * 400;
            let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
            let mp = (5 * doy + 2) / 153;
            let d = doy - (153 * mp + 2) / 5 + 1;
            let m = if mp < 10 { mp + 3 } else { mp - 9 };
            (if m <= 2 { y + 1 } else { y }, m, d)
        };
        format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{se:02}.{msec:03}Z")
    }
    fn view(summary: &str, valid: u64, ago: i64, stale: bool) -> serde_json::Value {
        json!({"conditions":[{"session":"w5","subject":"Worker w5 exit blocked","summary":summary,"stale":stale,"valid_seconds":valid,"observed_at":stamped(ago)}]})
    }
    #[test]
    fn parse_roundtrip() {
        let s = stamped(0);
        assert!(parse_at(&s).is_some(), "{s}");
        assert!(parse_at("bogus").is_none());
        assert!(parse_at("2026-12-11T01:22:16Z").is_some());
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
