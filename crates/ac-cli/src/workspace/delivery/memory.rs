use super::generated;
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |now| now.as_secs())
}

struct Line {
    channel: String,
    kind: String,
    seen: u64,
    succeeded: bool,
    pending: Option<u64>,
    detail: String,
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

pub(crate) struct Due {
    pub(crate) detail: String,
    pub(crate) since: u64,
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
    let succeeded = absent_succeeded || details.is_empty();
    let mut known = lines(old);
    known.retain_mut(|line| {
        if line.kind != kind {
            return true;
        }
        line.seen = line.seen.min(now);
        let observed = current.contains(&line.detail);
        line.succeeded |= !observed && succeeded;
        if generated::fault_forgotten(line.succeeded, now.saturating_sub(line.seen)) {
            return false;
        }
        if observed {
            line.seen = now;
            line.succeeded = false;
        }
        true
    });
    let mut due = Vec::new();
    for (detail, current) in details.iter().zip(current) {
        if !tell {
            break;
        }
        let same = known
            .iter()
            .find(|line| line.channel == channel && line.kind == kind && line.detail == current);
        let since = match same {
            Some(line) => line.pending,
            None => {
                known.push(Line {
                    channel: channel.to_owned(),
                    kind: kind.to_owned(),
                    seen: now,
                    succeeded: false,
                    pending: Some(now),
                    detail: current,
                });
                Some(now)
            }
        };
        if let Some(since) = since {
            due.push(Due {
                detail: detail.clone(),
                since,
            });
        }
    }
    (text(&known), due)
}

pub(crate) fn acknowledged(
    old: &str,
    channel: &str,
    kind: &str,
    detail: &str,
    since: u64,
) -> String {
    let detail = one_line(detail);
    let mut known = lines(old);
    for line in &mut known {
        if line.channel == channel
            && line.kind == kind
            && line.detail == detail
            && line.pending == Some(since)
        {
            line.pending = None;
        }
    }
    text(&known)
}

pub(crate) fn reminder_observed(
    old: &str,
    identity: &str,
    owed: bool,
    new: u64,
) -> (String, Option<u64>) {
    let (held, pending) = match old.split_once('?') {
        Some((held, since)) => (held, since.parse().ok()),
        None => (old, None),
    };
    if !owed {
        (identity.to_owned(), None)
    } else if held == identity {
        (old.to_owned(), pending)
    } else {
        (format!("{identity}?{new}"), Some(new))
    }
}

pub(crate) fn reminder_acknowledged(old: &str, identity: &str, since: u64) -> String {
    if old == format!("{identity}?{since}") {
        identity.to_owned()
    } else {
        old.to_owned()
    }
}

#[cfg(test)]
mod tests;
