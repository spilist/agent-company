use super::generated::{self, Due, Line, Reminder};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |now| now.as_secs())
}

fn lines(text: &str) -> Vec<Line> {
    let parse = |line: &str| {
        let mut words = line.splitn(4, ' ').map(str::to_owned);
        let (channel, kind, seen, detail) =
            (words.next()?, words.next()?, words.next()?, words.next()?);
        let (seen, pending) = match seen.split_once('?') {
            Some((seen, since)) => (seen, Some(since.parse().ok()?)),
            None => (seen.as_str(), None),
        };
        Some(Line {
            channel,
            kind,
            succeeded: seen.ends_with('+'),
            seen: seen.trim_end_matches('+').parse().ok()?,
            pending,
            detail,
        })
    };
    text.lines().filter_map(parse).collect()
}

fn text(lines: &[Line]) -> String {
    let line = |line: &Line| {
        let succeeded = if line.succeeded { "+" } else { "" };
        let pending = line.pending.map_or(String::new(), |at| format!("?{at}"));
        let Line {
            channel,
            kind,
            seen,
            detail,
            ..
        } = line;
        format!("{channel} {kind} {seen}{succeeded}{pending} {detail}\n")
    };
    lines.iter().map(line).collect()
}

fn one_line(detail: &str) -> String {
    detail.replace('\n', " ")
}

fn reminder_text(state: &Reminder) -> String {
    match state.since {
        Some(since) => format!("{}?{since}", state.identity),
        None => state.identity.clone(),
    }
}

fn reminder_state(old: &str) -> Reminder {
    match old.split_once('?') {
        Some((identity, since)) => Reminder {
            identity: identity.to_owned(),
            since: since.parse().ok(),
        },
        None => Reminder {
            identity: old.to_owned(),
            since: None,
        },
    }
}

pub(crate) fn observed(
    old: &str,
    channel: &str,
    kind: &str,
    details: &[String],
    absent_succeeded: bool,
    tell: bool,
    now: u64,
) -> (String, Vec<Due>) {
    let current: Vec<String> = details.iter().map(|detail| one_line(detail)).collect();
    let known = generated::fault_lines_after(&lines(old), kind, &current, absent_succeeded, now);
    let fault = generated::fault_observed(&known, channel, kind, &current, tell, now);
    (text(&fault.lines), fault.due)
}

pub(crate) fn acknowledged(
    old: &str,
    channel: &str,
    kind: &str,
    detail: &str,
    since: u64,
) -> String {
    let detail = one_line(detail);
    text(&generated::fault_acknowledged(
        &lines(old),
        channel,
        kind,
        &detail,
        since,
    ))
}

pub(crate) fn reminder_observed(
    old: &str,
    identity: &str,
    owed: bool,
    new: u64,
) -> (String, Option<u64>) {
    let state = reminder_state(old);
    let next = generated::reminder_observed(&state, identity, owed, new);
    let text = if owed && state.identity == identity {
        old.to_owned()
    } else {
        reminder_text(&next)
    };
    (text, next.since)
}

pub(crate) fn reminder_acknowledged(old: &str, identity: &str, since: u64) -> String {
    let state = reminder_state(old);
    let next = generated::reminder_acknowledged(&state, identity, since);
    if state.since == Some(since) && state.identity == identity {
        reminder_text(&next)
    } else {
        old.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fault_line_keeps_its_fields_through_the_file_text() {
        let line = Line {
            channel: "tool".to_owned(),
            kind: "input".to_owned(),
            seen: 7,
            succeeded: true,
            pending: Some(3),
            detail: "a b".to_owned(),
        };
        assert_eq!(lines(&text(std::slice::from_ref(&line))), [line]);
    }
}
