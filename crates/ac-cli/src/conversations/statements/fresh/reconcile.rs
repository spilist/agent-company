use super::super::ArchivedUser;
use super::hook::HookData;
use crate::{conversations::reader::instant, workspace::origin::Sender};
use serde::Serialize;
use std::{borrow::Cow, collections::HashMap, path::Path};

#[derive(Debug, Default, Serialize, PartialEq, Eq)]
pub struct Captures {
    person: usize,
    sent_by_ac: usize,
    automated: usize,
    pub(super) unmatched_ids: Vec<i64>,
}

fn command(text: &str) -> Option<String> {
    let (message, rest) = match text.strip_prefix("<command-message>") {
        Some(tag) => {
            let (message, rest) = tag.split_once("</command-message>")?;
            (Some(message), rest.trim_start())
        }
        None => (None, text),
    };
    let (name, rest) = rest
        .strip_prefix("<command-name>/")?
        .split_once("</command-name>")?;
    if name.is_empty()
        || name.contains(['<', '>'])
        || name.contains(char::is_whitespace)
        || message.is_some_and(|message| message != name)
    {
        return None;
    }
    let rest = rest.trim();
    let args = if rest.is_empty() {
        ""
    } else {
        rest.strip_prefix("<command-args>")?
            .strip_suffix("</command-args>")?
    };
    if args.contains("</command-args>") {
        return None;
    }
    Some(if args.is_empty() {
        format!("/{name}")
    } else {
        format!("/{name} {args}")
    })
}

fn align(
    hooks: &HookData,
    archived: &[ArchivedUser],
    source: usize,
    matches: &mut [Option<usize>],
) {
    let (agent, log) = &hooks.source_pairs[source];
    let canon = Path::new(log).canonicalize().ok();
    let path = canon.as_deref().and_then(Path::to_str).unwrap_or(log);
    let rows: Vec<_> = hooks
        .rows
        .iter()
        .enumerate()
        .filter(|(_, row)| row.source == Some(source) && row.at.is_some())
        .collect();
    let mut by_text: HashMap<Cow<'_, str>, Vec<usize>> = HashMap::new();
    for (i, event) in archived.iter().enumerate() {
        if !event
            .sources
            .iter()
            .any(|(provider, origin)| provider == agent && origin == path)
        {
            continue;
        }
        by_text
            .entry(Cow::Borrowed(&event.text))
            .or_default()
            .push(i);
        if agent == "claude"
            && let Some(surface) = command(&event.text)
        {
            by_text.entry(Cow::Owned(surface)).or_default().push(i);
        }
    }
    let candidates = |text: &str| by_text.get(text).map_or(&[][..], Vec::as_slice);
    let mut start = 0;
    for &(index, row) in &rows {
        let events = candidates(&row.text);
        if let Some(&event) = events.get(events.partition_point(|&i| i < start)) {
            matches[index] = Some(event);
            start = event + 1;
        }
    }
    let mut end = archived.len();
    let (mut first_receipt, mut last_receipt) = (i64::MAX, i64::MIN);
    let (mut first_message, mut last_message) = (i64::MAX, i64::MIN);
    for &(index, row) in rows.iter().rev() {
        let events = candidates(&row.text);
        let before = events.partition_point(|&i| i < end);
        let Some(&event) = events[..before].last() else {
            matches[index] = None;
            continue;
        };
        end = event;
        let entry = &archived[event];
        let Some((at, time)) = row.at.zip(instant(&entry.time)) else {
            matches[index] = None;
            continue;
        };
        if matches[index] != Some(event) || entry.sender == Sender::Unknown {
            matches[index] = None;
            continue;
        }
        let second = time.unix_timestamp();
        first_receipt = first_receipt.min(at);
        last_receipt = last_receipt.max(at);
        first_message = first_message.min(second);
        last_message = last_message.max(second);
    }
    if last_receipt < first_message || last_message < first_receipt {
        for (index, _) in rows {
            matches[index] = None;
        }
    }
}

pub(super) fn reconcile(hooks: &HookData, archived: &[ArchivedUser]) -> Captures {
    let mut matches = vec![None; hooks.rows.len()];
    for source in 0..hooks.source_pairs.len() {
        align(hooks, archived, source, &mut matches);
    }
    let mut uses = vec![0; archived.len()];
    for &event in matches.iter().flatten() {
        uses[event] += 1;
    }
    let mut result = Captures::default();
    for (row, matched) in hooks.rows.iter().zip(matches) {
        let sender = matched
            .filter(|&index| uses[index] == 1)
            .map(|index| archived[index].sender);
        match sender {
            Some(Sender::Person) => result.person += 1,
            Some(Sender::SentByAc) => result.sent_by_ac += 1,
            Some(Sender::Automated) => result.automated += 1,
            _ => result.unmatched_ids.push(row.id),
        }
    }
    result
}
