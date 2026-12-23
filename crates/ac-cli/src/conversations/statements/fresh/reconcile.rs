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
    use super::super::super::tests::{SESSION, notice, shape, write_rows};
    use super::super::{evidence, hook::HookRow, source::catch_up, statements};
    use super::*;
    use crate::conversations::test_support::{delivery_store, message, write_log};
    use serde_json::{Value, json};

    /// Midnight of the day `shape` stamps its rows with.
    const DAY: i64 = 1_796_688_000;

    type Receipts<'a> = &'a [(i64, &'a str)];

    fn hook(id: usize, source: usize, second: i64, text: &str) -> HookRow {
        HookRow {
            id: id as i64,
            source: Some(source),
            text: text.into(),
            at: DAY.checked_add(second),
        }
    }

    fn hooks(rows: Vec<HookRow>, logs: &[String]) -> HookData {
        HookData {
            rows,
            source_pairs: logs.iter().map(|l| ("claude".into(), l.clone())).collect(),
            null_source_rows: 0,
            gaps: 0,
        }
    }

    /// Imports each log and matches the receipts recorded for it, in order, as a read does.
    fn read(logs: &[(&[Value], Receipts)]) -> Captures {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        delivery_store(root, &[("d-1", SESSION), ("d-2", SESSION)]);
        let (mut received, mut names, mut evidence) = (Vec::new(), Vec::new(), Vec::new());
        for (source, (rows, receipts)) in logs.iter().enumerate() {
            let log = root.join(format!("{source}.jsonl"));
            write_rows(&log, rows);
            names.push(log.to_str().unwrap().to_owned());
            assert_eq!(
                catch_up(root, "claude", &names[source], SESSION).0.error,
                None
            );
            evidence.push(evidence::read("claude", &log));
            for (second, text) in *receipts {
                received.push(hook(received.len() + 1, source, *second, text));
            }
        }
        let found = statements(root, root, SESSION, Sender::Person).unwrap();
        reconcile(&hooks(received, &names), &found.archived_users, &evidence)
    }

    fn person(uuid: &str, second: u16, text: &str) -> Value {
        shape("typed", uuid, second, text)
    }

    #[test]
    fn a_receipt_counts_only_for_the_one_message_it_can_have_become() {
        let twice = [person("one", 5, "first"), person("two", 5, "second")];
        let again = [person("one", 1, "first"), person("two", 2, "again")];
        let lone = [person("old", 2, "again")];
        let marked = [
            person("one", 5, "first"),
            shape("summary", "summary", 5, "compacted"),
            shape("command", "unowned", 5, "unowned"),
        ];
        let late = |second| [person("late", second, "first"), person("two", 30, "again")];
        let [one, middle, two] = [(5, "first"), (5, "middle"), (5, "second")];
        let first = |second| person("p-1", second, "first");
        let zero = || person("p-0", 1, "zero");
        let meta = |second| shape("meta", "m-1", second, "note");
        let [start, given, note] = [(1, "zero"), (10, "first"), (27, "note")];
        let [compacted, unowned] = [(5, "compacted"), (5, "unowned")];
        let cases: [(&[Value], Receipts, &[i64]); 24] = [
            (&twice, &[one, two], &[]),
            (&twice, &[two, one], &[1, 2]),
            (&twice, &[one, middle, two], &[2]),
            (&twice, &[one, two, two], &[2, 3]),
            (&marked, &[one, compacted, unowned], &[2, 3]),
            (&again, &[(1, "first"), (2, "again")], &[]),
            (&again, &[(1, "first"), (3, "again")], &[2]),
            (&again, &[(1, "first"), (27, "again")], &[2]),
            (&again, &[(1, "first"), (301, "again")], &[2]),
            (&again, &[(301, "first"), (302, "again")], &[1, 2]),
            (&lone, &[(2, "again")], &[]),
            (&lone, &[(1, "again")], &[1]),
            (&lone, &[(3, "again")], &[1]),
            (&lone, &[(-120, "again")], &[1]),
            (&lone, &[(i64::MAX, "again")], &[1]),
            (&late(26), &[(1, "first"), (30, "again")], &[]),
            (&late(27), &[(1, "first"), (30, "again")], &[1]),
            // Evidence that is out of order with the receipts cannot hide a new prompt.
            (&[meta(2), first(10)], &[given, note], &[2]),
            (&[meta(2), first(10)], &[note], &[1]),
            (&[meta(10), first(10)], &[given, note], &[2]),
            (&[first(10), meta(30)], &[(5, "note"), given], &[1]),
            (&[zero(), meta(2), first(10)], &[start, given, note], &[3]),
            (&[zero(), meta(12), first(14)], &[start, given, note], &[3]),
            (&[person("old", 2, "note"), meta(3)], &[note], &[1]),
        ];
        for (rows, receipts, unmatched) in cases {
            let captures = read(&[(rows, receipts)]);
            assert_eq!(captures.unmatched_ids, unmatched, "{receipts:?}");
            assert_eq!(captures.person, receipts.len() - unmatched.len());
        }
        let swapped = read(&[(&twice[..1], &[two]), (&twice[1..], &[one])]);
        assert_eq!(swapped.unmatched_ids, [1, 2]);
    }

    #[test]
    fn receipts_are_counted_by_sender_and_codex_context_is_not_a_receipt() {
        let mut print = person("print", 5, "automated");
        print["origin"] = json!({"kind": "service"});
        let (one, two) = (notice("d-1"), notice("d-2"));
        let rows = [
            person("p-1", 1, "first"),
            person("s-1", 2, &one),
            shape("queued-attachment", "p-2", 3, "queued"),
            person("s-2", 4, &two),
            print,
            shape("summary", "summary", 6, "corrected"),
            person("p-3", 19, "corrected"),
        ];
        let receipts = [
            (2, "first"),
            (3, &one[..]),
            (4, "queued"),
            (5, &two),
            (5, "automated"),
            (6, "corrected"),
        ];
        let counts = |c: &Captures| (c.person, c.sent_by_ac, c.automated, c.unmatched_ids.clone());
        assert_eq!(counts(&read(&[(&rows, &receipts)])), (3, 2, 1, vec![]));
        assert_eq!(
            counts(&read(&[(&rows[..6], &receipts)])),
            (2, 2, 1, vec![6])
        );

        let directory = tempfile::tempdir().unwrap();
        let log = directory.path().join("rollout.jsonl");
        write_log(&log, &[message(1, "user", "said")]);
        assert!(evidence::read("codex", &log).is_empty());
    }

    #[test]
    fn a_typed_command_matches_only_its_own_arguments() {
        let xml = |args: &str| {
            format!(
                "<command-message>demo</command-message>\n<command-name>/demo</command-name>\n<command-args>{args}</command-args>"
            )
        };
        for text in [
            "/demo before".to_owned(),
            "Use /demo after in prose.".to_owned(),
            xml("before"),
            "<command-name>/demo</command-name>".into(),
            format!("{}\ntrailing", xml("after")),
        ] {
            let captures = read(&[(&[person("one", 5, &text)], &[(5, "/demo after")])]);
            assert_eq!(captures.unmatched_ids, [1], "{text}");
        }
        let edited = person("edit", 5, &xml("after"));
        let rows = [person("old", 5, "/demo before"), edited];
        let captures = read(&[(&rows, &[(5, "/demo before"), (5, "/demo after")])]);
        assert_eq!((captures.person, captures.unmatched_ids), (2, vec![]));
    }

    #[test]
    fn only_a_positive_mark_near_in_time_accounts_for_an_unarchived_receipt() {
        let first = || person("p-1", 1, "first");
        let task = |second| shape("notification", "n-1", second, "note");
        let absorbed = || shape("notification-attachment", "d-9", 20, "note");
        let metas = |one, two| {
            [("m-1", one), ("m-2", two)].map(|(id, second)| shape("meta", id, second, "note"))
        };
        let meta = |second| metas(second, 0)[0].clone();
        let mut removed = shape("remove", "", 202, "note");
        removed["deliveryId"] = json!("d-9");
        let mut conflict = person("c-1", 10, "note");
        conflict["promptSource"] = json!("system");
        let mut sidechain = task(10);
        sidechain["isSidechain"] = json!(true);
        let enqueue = |second| shape("enqueue", "", second, "note");
        let popped = |content| shape("popAll", "", 12, content);
        let dequeue = || shape("dequeue", "", 12, "");
        let plain = |second| shape("command", "u-1", second, "note");
        let (note, sent) = ("automated:meta", "automated:task-notification");
        // Rows after the first message, receipts of "note", and the evidence each one finds.
        let cases: [(Vec<Value>, &[i64], &[&str]); 21] = [
            (vec![enqueue(10), dequeue(), task(10)], &[10], &[sent]),
            (vec![enqueue(20), removed, absorbed()], &[203], &[sent]),
            (vec![enqueue(20), absorbed()], &[203], &[""]),
            (vec![enqueue(10), popped("note")], &[10], &["withdrawn"]),
            (vec![enqueue(10), dequeue()], &[10], &[""]),
            (vec![enqueue(10), dequeue(), popped("note")], &[10], &[""]),
            (vec![enqueue(10), popped("note\nmore")], &[10], &[""]),
            (vec![enqueue(10), popped("note"), plain(14)], &[10], &[""]),
            (vec![plain(10)], &[10], &[""]),
            (vec![conflict], &[10], &[""]),
            (vec![sidechain], &[10], &[""]),
            (metas(300, 1500).into(), &[300, 1500], &[note, note]),
            (metas(30, 30).into(), &[30, 30], &[note, note]),
            (vec![task(10)], &[10, 11], &[sent, ""]),
            (vec![task(70)], &[10], &[sent]),
            (vec![task(10)], &[70], &[sent]),
            (vec![task(71)], &[10], &[""]),
            (vec![task(10)], &[71], &[""]),
            (vec![task(26), person("p-2", 10, "other")], &[27], &[sent]),
            (vec![meta(1)], &[27], &[""]),
            (vec![task(10), meta(11)], &[12, 13], &[sent, note]),
        ];
        for (index, (rest, seconds, expected)) in cases.into_iter().enumerate() {
            let rows = [vec![first()], rest].concat();
            let notes = seconds.iter().map(|second| (*second, "note"));
            let receipts: Vec<_> = [(1, "first")].into_iter().chain(notes).collect();
            let captures = read(&[(&rows, &receipts)]);
            let found: Vec<_> = (2..=receipts.len() as i64)
                .map(|id| {
                    let row = captures.unarchived.iter().find(|row| row.id == id);
                    let evidence = row.map_or("", |row| &row.evidence[..]);
                    assert_eq!(evidence.is_empty(), captures.unmatched_ids.contains(&id));
                    evidence
                })
                .collect();
            assert_eq!((captures.person, &found[..]), (1, expected), "case {index}");
        }
        let other = read(&[
            (&[first()], &[(1, "first"), (10, "note")]),
            (&[person("p-2", 5, "second"), task(10)], &[(5, "second")]),
        ]);
        assert_eq!(other.unmatched_ids, [2]);
    }

    #[test]
    fn an_archived_row_is_never_evidence() {
        let hooks = hooks(vec![hook(7, 0, 100, "notice")], &["/no/such/log".into()]);
        let evidence = vec![vec![Record {
            id: Some("row-1".into()),
            text: "notice".into(),
            time: OffsetDateTime::from_unix_timestamp(DAY + 100).ok(),
            basis: Basis::Automated("task-notification".into()),
        }]];
        for (event, unmatched) in [("row-0", vec![]), ("row-1", vec![7])] {
            let archived = ArchivedUser {
                event: event.into(),
                time: "2026-12-08T00:00:00Z".into(),
                text: "other".into(),
                sender: Sender::Person,
                sources: Vec::new(),
            };
            let captures = reconcile(&hooks, &[archived], &evidence);
            assert_eq!(captures.unarchived.len(), 1 - unmatched.len());
            assert_eq!(captures.unmatched_ids, unmatched);
        }
    }
}
