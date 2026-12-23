use super::super::super::tests::{SESSION, notice, shape, write_rows};
use super::super::{evidence, hook::HookRow, source::catch_up, statements};
use super::*;
use crate::conversations::test_support::{delivery_store, message, write_log};
use serde_json::{Value, json};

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

fn read(logs: &[(&[Value], Receipts)]) -> Captures {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    delivery_store(root, &[("d-1", SESSION), ("d-2", SESSION)]);
    let (mut received, mut names, mut evidence) = (Vec::new(), Vec::new(), Vec::new());
    for (source, (rows, receipts)) in logs.iter().enumerate() {
        let log = root.join(format!("{source}.jsonl"));
        write_rows(&log, rows);
        names.push(log.to_str().unwrap().to_owned());
        let (state, _) = catch_up(root, "claude", &names[source], SESSION);
        assert_eq!(state.error, None);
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
    let same = [person("one", 5, "same"), person("two", 6, "same")];
    let lone = [person("old", 2, "again")];
    let mut unowned_row = person("unowned", 5, "unowned");
    unowned_row.as_object_mut().unwrap().remove("origin");
    let marked = [
        person("one", 5, "first"),
        shape("summary", "summary", 5, "compacted"),
        unowned_row,
    ];
    let late = |second| [person("late", second, "first"), person("two", 30, "again")];
    let [one, middle, two] = [(5, "first"), (5, "middle"), (5, "second")];
    let first = |second| person("p-1", second, "first");
    let zero = || person("p-0", 1, "zero");
    let meta = |second| shape("meta", "m-1", second, "note");
    let [start, given, note] = [(1, "zero"), (10, "first"), (27, "note")];
    let [compacted, unowned] = [(5, "compacted"), (5, "unowned")];
    let cases: [(&[Value], Receipts, &[i64]); 26] = [
        (&same, &[(5, "same"), (6, "same")], &[]),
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
        (&late(1), &[(24, "first"), (30, "again")], &[]),
        (&late(26), &[(1, "first"), (30, "again")], &[]),
        (&late(27), &[(1, "first"), (30, "again")], &[1]),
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
        assert_eq!(captures.unmatched_ids, unmatched, "{rows:?} {receipts:?}");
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
    let mut rows = [
        person("p-1", 1, "first"),
        person("s-1", 2, &one),
        shape("queued-attachment", "p-2", 3, "queued"),
        person("s-2", 4, &two),
        print,
        shape("summary", "summary", 6, "corrected"),
        person("p-3", 19, "corrected"),
    ];
    rows[0]["timestamp"] = json!("2026-12-08T09:00:01+09:00");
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
    let name = "<command-message>demo</command-message>\n<command-name>/demo</command-name>";
    let xml = |args: &str| format!("{name}\n<command-args>{args}</command-args>");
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
    let absorbed = || {
        let mut row = shape("notification-attachment", "n-9", 20, "note");
        row["attachment"]["delivery_id"] = json!("d-9");
        row
    };
    let metas = |one, two| {
        [("m-1", one), ("m-2", two)].map(|(id, second)| {
            let mut row = shape("meta", id, second, "note");
            row["promptSource"] = json!("system");
            row
        })
    };
    let meta = |second| metas(second, 0)[0].clone();
    let mut removed = shape("remove", "", 202, "note");
    removed["deliveryId"] = json!("d-9");
    let mut conflict = person("c-1", 10, "note");
    conflict["promptSource"] = json!("system");
    let mut sidechain = task(10);
    sidechain["isSidechain"] = json!(true);
    let mut unsourced = task(10);
    unsourced.as_object_mut().unwrap().remove("promptSource");
    let draft = shape("enqueue", "", 9, "draft");
    let enqueue = |second| shape("enqueue", "", second, "note");
    let popped = |content| shape("popAll", "", 12, content);
    let dequeue = || shape("dequeue", "", 12, "");
    let plain = |second| shape("command", "u-1", second, "note");
    let (note, sent) = ("automated:meta", "automated:task-notification");
    let cases: [(Vec<Value>, &[i64], &[&str]); 23] = [
        (vec![enqueue(10), dequeue(), task(10)], &[10], &[sent]),
        (vec![enqueue(20), removed, absorbed()], &[203], &[sent]),
        (vec![enqueue(20), absorbed()], &[203], &[""]),
        (vec![enqueue(10), popped("note")], &[10], &["withdrawn"]),
        (vec![enqueue(10), dequeue()], &[10], &[""]),
        (vec![enqueue(10), dequeue(), popped("note")], &[10], &[""]),
        (vec![enqueue(10), popped("note\nmore")], &[10], &[""]),
        (vec![enqueue(10), popped("note"), plain(14)], &[10], &[""]),
        (
            vec![draft, enqueue(10), popped("draft\nnote")],
            &[10],
            &[""],
        ),
        (vec![unsourced], &[10], &[sent]),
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
        let withdrawn: Vec<i64> = (2..)
            .zip(&found)
            .filter(|(_, evidence)| **evidence == "withdrawn")
            .map(|(id, _)| id)
            .collect();
        assert_eq!(captures.withdrawn_ids(), withdrawn);
        assert_eq!(
            (captures.person, &found[..]),
            (1, expected),
            "case {index}: {rows:?} {receipts:?}"
        );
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
