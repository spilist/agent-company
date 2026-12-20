use super::super::ArchivedUser;
use super::evidence::{Basis, Record};
use super::hook::HookData;
use crate::{conversations::reader::instant, workspace::origin::Sender};
use serde::Serialize;
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    path::Path,
};

#[derive(Debug, Default, Serialize, PartialEq, Eq)]
pub struct Captures {
    person: usize,
    sent_by_ac: usize,
    automated: usize,
    pub(super) unmatched_ids: Vec<i64>,
    /// Receipts with no archived event that the source log accounts for, each with its basis.
    unarchived: Vec<Unarchived>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Unarchived {
    id: i64,
    evidence: String,
}

impl Captures {
    /// Receipts a person queued and pulled back before delivery: typed, but never received.
    pub fn withdrawn_ids(&self) -> Vec<i64> {
        self.unarchived
            .iter()
            .filter(|row| row.evidence == "withdrawn")
            .map(|row| row.id)
            .collect()
    }
}

/// The farthest a source record's time may lie from the receipt's second it accounts for.
const EVIDENCE_WINDOW: i64 = 60;

/// Pairs receipts left without an archived event with unarchived source records, one to one in
/// source order, by complete text and a time within the window; unpaired receipts stay unknown.
fn account(
    hooks: &HookData,
    archived: &[ArchivedUser],
    open: &[usize],
    evidence: &[Vec<Record>],
) -> Vec<Option<Basis>> {
    let stored: HashSet<&str> = archived.iter().map(|user| user.event.as_str()).collect();
    let mut cursor = vec![0; evidence.len()];
    open.iter()
        .map(|&index| {
            let row = &hooks.rows[index];
            let (source, at) = (row.source?, row.at?);
            let records = evidence.get(source)?;
            let offset = records[cursor[source]..].iter().position(|record| {
                record.text == row.text
                    && record.id.as_deref().is_none_or(|id| !stored.contains(id))
                    && record
                        .second
                        .is_some_and(|second| (second - at).abs() <= EVIDENCE_WINDOW)
            })?;
            let found = cursor[source] + offset;
            cursor[source] = found + 1;
            Some(records[found].basis.clone())
        })
        .collect()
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

pub(super) fn reconcile(
    hooks: &HookData,
    archived: &[ArchivedUser],
    evidence: &[Vec<Record>],
) -> Captures {
    let mut matches = vec![None; hooks.rows.len()];
    for source in 0..hooks.source_pairs.len() {
        align(hooks, archived, source, &mut matches);
    }
    let mut uses = vec![0; archived.len()];
    for &event in matches.iter().flatten() {
        uses[event] += 1;
    }
    let senders: Vec<_> = matches
        .into_iter()
        .map(|matched| {
            matched
                .filter(|&index| uses[index] == 1)
                .map(|index| archived[index].sender)
                .filter(|sender| *sender != Sender::Unknown)
        })
        .collect();
    let open: Vec<usize> = (0..hooks.rows.len())
        .filter(|&index| senders[index].is_none())
        .collect();
    let mut accounted = open
        .iter()
        .copied()
        .zip(account(hooks, archived, &open, evidence));
    let mut result = Captures::default();
    for (index, (row, sender)) in hooks.rows.iter().zip(senders).enumerate() {
        match sender {
            Some(Sender::Person) => result.person += 1,
            Some(Sender::SentByAc) => result.sent_by_ac += 1,
            Some(Sender::Automated) => result.automated += 1,
            _ => {
                let basis = accounted
                    .next()
                    .filter(|(open, _)| *open == index)
                    .and_then(|(_, basis)| basis);
                match basis {
                    Some(Basis::Automated(label)) => result.unarchived.push(Unarchived {
                        id: row.id,
                        evidence: format!("automated:{label}"),
                    }),
                    Some(Basis::Withdrawn) => result.unarchived.push(Unarchived {
                        id: row.id,
                        evidence: "withdrawn".into(),
                    }),
                    None => result.unmatched_ids.push(row.id),
                }
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::super::hook::HookRow;
    use super::*;

    /// A record an earlier import archived cannot also account for a receipt, whatever the
    /// current adapter decodes: one row is never used twice.
    #[test]
    fn an_archived_row_is_never_evidence() {
        let hooks = HookData {
            rows: vec![HookRow {
                id: 7,
                source: Some(0),
                text: "notice".into(),
                at: Some(100),
            }],
            source_pairs: vec![("claude".into(), "/no/such/log".into())],
            null_source_rows: 0,
            gaps: 0,
        };
        let archived = |event: &str| ArchivedUser {
            event: event.into(),
            time: "2026-12-08T00:00:00Z".into(),
            text: "other".into(),
            sender: Sender::Person,
            sources: Vec::new(),
        };
        let evidence = vec![vec![Record {
            id: Some("row-1".into()),
            text: "notice".into(),
            second: Some(100),
            basis: Basis::Automated("task-notification".into()),
        }]];
        let free = reconcile(&hooks, &[archived("row-0")], &evidence);
        assert_eq!(free.unmatched_ids, Vec::<i64>::new());
        assert_eq!(free.unarchived.len(), 1);
        let taken = reconcile(&hooks, &[archived("row-1")], &evidence);
        assert_eq!(taken.unmatched_ids, vec![7]);
        assert!(taken.unarchived.is_empty());
    }
}
