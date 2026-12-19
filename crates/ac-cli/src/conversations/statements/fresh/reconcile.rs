use super::super::ArchivedUser;
use super::hook::HookRow;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

fn epoch(timestamp: &str) -> Option<i64> {
    OffsetDateTime::parse(timestamp, &Rfc3339)
        .ok()
        .map(|time| time.unix_timestamp())
}

fn compatible_text(hook: &str, archived: &str) -> bool {
    if hook == archived {
        return true;
    }
    let Some(rest) = hook.strip_prefix('/') else {
        return false;
    };
    let name = rest.split_whitespace().next().unwrap_or_default();
    if name.is_empty() {
        return false;
    }
    let slash = format!("/{name}");
    let command = format!("<command-message>{name}<");
    [slash, command].iter().any(|needle| {
        archived.match_indices(needle).any(|(index, _)| {
            archived[index + needle.len()..]
                .chars()
                .next()
                .is_none_or(|next| !next.is_ascii_alphanumeric() && next != '-' && next != '_')
        })
    })
}

pub(super) fn reconcile(rows: &[HookRow], archived: &[ArchivedUser]) -> u64 {
    let events: Vec<(i64, &str)> = archived
        .iter()
        .filter_map(|event| epoch(&event.time).map(|second| (second, event.text.as_str())))
        .collect();
    let mut used = vec![false; events.len()];
    let mut unmatched = 0u64;
    for row in rows {
        let Some(at) = row.at else {
            unmatched += 1;
            continue;
        };
        let found = events.iter().enumerate().find(|(index, (second, text))| {
            !used[*index] && second.abs_diff(at) <= 5 && compatible_text(&row.text, text)
        });
        match found {
            Some((index, _)) => used[index] = true,
            None => unmatched += 1,
        }
    }
    unmatched
}
