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
use time::OffsetDateTime;

#[derive(Debug, Default, Serialize, PartialEq, Eq)]
pub struct Captures {
    person: usize,
    sent_by_ac: usize,
    automated: usize,
    pub(super) unmatched_ids: Vec<i64>,
    unarchived: Vec<Unarchived>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Unarchived {
    id: i64,
    evidence: String,
}

impl Captures {
    pub fn withdrawn_ids(&self) -> Vec<i64> {
        self.unarchived
            .iter()
            .filter(|row| row.evidence == "withdrawn")
            .map(|row| row.id)
            .collect()
    }
}

const EVIDENCE_WINDOW: u64 = 60;
const MATCH_WINDOW: u64 = 25;

#[derive(Clone, Copy)]
struct Limit {
    first_receipt: i64,
    after: Option<OffsetDateTime>,
    until: i64,
}

impl Limit {
    fn allows(&self, time: OffsetDateTime, receipt: i64) -> bool {
        let second = time.unix_timestamp();
        second.abs_diff(receipt) <= EVIDENCE_WINDOW
            && (self.first_receipt..=self.until).contains(&second)
            && self.after.is_none_or(|event| event < time)
    }
}

fn account(
    hooks: &HookData,
    archived: &[ArchivedUser],
    open: &[usize],
    evidence: &[Vec<Record>],
    limits: &[Limit],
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
                        .time
                        .is_some_and(|time| limits[index].allows(time, at))
            })?;
            let found = cursor[source] + offset;
            cursor[source] = found + 1;
            Some(records[found].basis.clone())
        })
        .collect()
}

fn evidence_limits(hooks: &HookData, matched: &[Option<OffsetDateTime>]) -> Vec<Limit> {
    let open = Limit {
        first_receipt: i64::MAX,
        after: None,
        until: i64::MAX,
    };
    let mut limits = vec![open; hooks.rows.len()];
    let mut seen = vec![open; hooks.source_pairs.len()];
    for ((row, event), limit) in hooks.rows.iter().zip(matched).zip(&mut limits) {
        let (Some(source), Some(at)) = (row.source, row.at) else {
            continue;
        };
        let seen = &mut seen[source];
        seen.first_receipt = seen.first_receipt.min(at);
        *limit = *seen;
        seen.after = seen.after.max(*event);
    }
    for ((row, event), limit) in hooks.rows.iter().zip(matched).zip(&mut limits).rev() {
        let (Some(source), Some(at)) = (row.source, row.at) else {
            continue;
        };
        limit.until = seen[source].until;
        if let Some(event) = event {
            seen[source].until = limit.until.min(at.max(event.unix_timestamp()));
        }
    }
    limits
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
        if let Some(surface) =
            ac_agents::agent(agent).and_then(|adapter| adapter.command_surface(&event.text))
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
    for &(index, row) in rows.iter().rev() {
        let events = candidates(&row.text);
        let before = events.partition_point(|&i| i < end);
        let Some(&event) = events[..before].last() else {
            matches[index] = None;
            continue;
        };
        end = event;
        if matches[index] != Some(event) {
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
    let mut spans = vec![(i64::MAX, i64::MIN, i64::MIN); hooks.source_pairs.len()];
    let senders: Vec<_> = hooks
        .rows
        .iter()
        .zip(&matches)
        .map(|(row, matched)| {
            let index = matched.filter(|&index| uses[index] == 1)?;
            let entry = &archived[index];
            let time = instant(&entry.time)?;
            let second = time.unix_timestamp();
            let at = row.at?;
            if entry.sender == Sender::Unknown || at.abs_diff(second) > MATCH_WINDOW {
                return None;
            }
            let (first, last, receipt) = &mut spans[row.source?];
            *first = (*first).min(second);
            *last = (*last).max(second);
            *receipt = (*receipt).max(at);
            Some((entry.sender, time))
        })
        .collect();
    let matched: Vec<_> = senders.iter().map(|s| s.map(|(_, time)| time)).collect();
    let limits = evidence_limits(hooks, &matched);
    let open: Vec<usize> = (0..hooks.rows.len())
        .filter(|&index| matches[index].is_none())
        .collect();
    let mut accounted = open
        .iter()
        .copied()
        .zip(account(hooks, archived, &open, evidence, &limits))
        .peekable();
    let mut result = Captures::default();
    for (index, (row, sender)) in hooks.rows.iter().zip(senders).enumerate() {
        let covered = row.source.zip(row.at).is_some_and(|(source, at)| {
            let (first, last, receipt) = spans[source];
            first <= receipt && at <= last
        });
        match sender.filter(|_| covered).map(|(sender, _)| sender) {
            Some(Sender::Person) => result.person += 1,
            Some(Sender::SentByAc) => result.sent_by_ac += 1,
            Some(Sender::Automated) => result.automated += 1,
            _ => {
                let basis = accounted
                    .next_if(|(open, _)| *open == index)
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

    #[test]
    fn an_archived_row_is_never_evidence() {
        let hooks = HookData {
            rows: vec![HookRow {
                id: 7,
                source: Some(0),
                text: "notice".into(),
                at: Some(100),
            }],
            source_pairs: vec![("provider".into(), "/no/such/log".into())],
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
            time: OffsetDateTime::from_unix_timestamp(100).ok(),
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
