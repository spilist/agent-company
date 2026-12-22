use super::generated;
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |now| now.as_secs())
}

pub(crate) fn settled(
    old: &str,
    channel: &str,
    kind: &str,
    details: &[String],
    absent_succeeded: bool,
    tell: bool,
    now: u64,
) -> (String, Vec<String>) {
    let one_line = |text: &str| text.replace('\n', " ");
    let current: Vec<String> = details.iter().map(|detail| one_line(detail)).collect();
    let succeeded = absent_succeeded || details.is_empty();
    let mut text = String::new();
    let mut told = Vec::new();
    for line in old.lines() {
        let mut words = line.splitn(4, ' ');
        let (Some(of_channel), Some(of_kind), Some(seen), Some(detail)) =
            (words.next(), words.next(), words.next(), words.next())
        else {
            continue;
        };
        let mut succeeded_since = seen.ends_with('+');
        let Ok(mut seen) = seen.trim_end_matches('+').parse::<u64>() else {
            continue;
        };
        if of_kind == kind {
            let observed = current.iter().any(|current| current == detail);
            succeeded_since |= !observed && succeeded;
            if generated::fault_forgotten(succeeded_since, now.saturating_sub(seen)) {
                continue;
            }
            if observed {
                told.push((of_channel, detail));
                seen = now;
                succeeded_since = false;
            }
        }
        let mark = if succeeded_since { "+" } else { "" };
        text += &format!("{of_channel} {of_kind} {seen}{mark} {detail}\n");
    }
    let mut fresh = Vec::new();
    for (detail, line) in details.iter().zip(&current) {
        if tell && !told.contains(&(channel, line.as_str())) {
            text += &format!("{channel} {kind} {now} {line}\n");
            fresh.push(detail.clone());
        }
    }
    (text, fresh)
}

#[cfg(test)]
mod tests;
