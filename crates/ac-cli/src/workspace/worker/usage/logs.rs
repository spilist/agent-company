use super::{Connection, Path, Result, Value, json, params, rules, storage};
use ac_agents::usage::{self, Counts, Record, Sessions, Spans};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
};

/// Unix milliseconds of a journal or log timestamp, parsed the same way for both.
fn millis(text: &str) -> Option<u64> {
    crate::workspace::task_time::timestamp(text)
        .and_then(|t| u64::try_from(t.unix_timestamp_nanos() / 1_000_000).ok())
}

/// Main tenures come from the delivery bind history and work from grants, each
/// timed by its own receipt or record. Enrollment and manage grants hold no role.
fn registered(root: &Path) -> Result<Sessions> {
    let journal = storage::read_database(&root.join("journal.sqlite3"))?;
    crate::workspace::delivery::main_history::ensure(&journal)?;
    let mut stmt = journal.prepare("WITH spans AS (
      SELECT b.session, 1 AS main, s.receipt->>'recorded_at' AS start, e.receipt->>'recorded_at' AS finish
      FROM main_binds b JOIN workspace_requests s ON s.sequence=b.sequence
      LEFT JOIN workspace_requests e ON e.sequence=b.until
      UNION ALL SELECT session, 0, document->>'recorded_at', revoked_at FROM workspace_grants
      WHERE EXISTS(SELECT 1 FROM json_each(document,'$.capabilities') WHERE value='work'))
      SELECT s.document->>'engine', s.document->>'provider_session', p.main, p.start, p.finish
      FROM workspace_sessions s LEFT JOIN spans p ON p.session=s.id
      WHERE s.document->>'provider_session' IS NOT NULL")?;
    let mut rows = stmt.query([])?;
    let mut sessions = Sessions::new();
    while let Some(r) = rows.next()? {
        let cli: String = r.get(0)?;
        if matches!(cli.as_str(), "watch" | "systemd") {
            continue;
        }
        let session = sessions.entry((cli, r.get(1)?)).or_default();
        let (Some(main), Some(start)) = (
            r.get::<_, Option<bool>>(2)?,
            r.get::<_, Option<String>>(3)?.as_deref().and_then(millis),
        ) else {
            continue;
        };
        let finish = match r.get::<_, Option<String>>(4)? {
            None => None,
            Some(text) => match millis(&text) {
                Some(at) => Some(at),
                None => continue,
            },
        };
        if main {
            &mut session.main
        } else {
            &mut session.work
        }
        .push((start, finish));
    }
    Ok(sessions)
}

type Holders = BTreeMap<String, (usage::Session, bool)>;

fn holds(spans: &Spans, at: u64) -> bool {
    spans
        .iter()
        .any(|(start, finish)| rules::held_at(*start, at, *finish))
}

/// Classifies every stored event at read time, so a late bind or revocation is
/// reflected on the next read and no stored role can go stale.
fn classify(db: &Connection, holders: Holders) -> Result<()> {
    let holders = std::sync::Arc::new(holders);
    for (name, owner) in [("usage_role", false), ("usage_owner", true)] {
        let holders = holders.clone();
        db.create_scalar_function(
            name,
            2,
            rusqlite::functions::FunctionFlags::SQLITE_DETERMINISTIC,
            move |c| {
                let source: String = c.get(0)?;
                let at = c.get::<i64>(1)?.max(0) as u64;
                let Some((session, complete)) = holders.get(&source) else {
                    return Ok(Some("unknown".to_owned()));
                };
                let starter = session.starter.as_ref().and_then(|key| holders.get(key));
                let role = if session.child && !owner {
                    rules::usage_role(true, false, false)
                } else {
                    rules::usage_owner(
                        session.child,
                        *complete && (!session.child || starter.is_some()),
                        holds(&session.main, at),
                        holds(&session.work, at),
                        starter.is_some_and(|(s, _)| holds(&s.main, at)),
                        starter.is_some_and(|(s, _)| holds(&s.work, at)),
                    )
                };
                Ok(serde_json::to_value(role)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_owned)))
            },
        )?;
    }
    Ok(())
}

#[derive(Default, Serialize, Deserialize)]
struct Cursor {
    offset: u64,
    high: [u64; 4],
    missing: [bool; 4],
    model: String,
    provider: String,
    gaps: bool,
    open_calls: BTreeSet<String>,
    #[serde(skip)]
    pending: bool,
}

impl Cursor {
    fn skip_record(&mut self) {
        self.gaps = true;
        // Only cumulative sources use these baselines. Keep the replay high-water marks.
        self.missing = [true; 4];
    }
}

pub(super) fn collect(
    db: &Connection,
    root: &Path,
    home: &Path,
    since: u64,
    refresh: bool,
) -> Result<Value> {
    let mut sessions = registered(root)?;
    let discovery = usage::discover(&mut sessions, home);
    let mut counts = BTreeMap::<String, [usize; 3]>::new();
    let mut holders = Holders::new();
    for ((cli, id), mut session) in sessions {
        let digest = |id: &str| storage::digest(format!("{cli}\0{id}").as_bytes());
        let source = digest(&id);
        let path = session.path.take();
        session.starter = session.starter.as_deref().map(digest);
        holders.insert(source.clone(), (session, discovery.complete(&cli)));
        let count = counts.entry(cli.clone()).or_default();
        count[0] += 1;
        if !refresh {
            count[2] += 1;
            continue;
        }
        let saved: Option<String> = db.query_row(
            "INSERT INTO sources VALUES(?,?,NULL) ON CONFLICT(source)
             DO UPDATE SET cli=excluded.cli RETURNING cursor",
            params![source, cli],
            |r| r.get(0),
        )?;
        let mut cursor: Cursor = saved
            .map(|v| serde_json::from_str(&v))
            .transpose()?
            .unwrap_or_default();
        let mut reader = Reader {
            db,
            source: &source,
            since,
            cursor: &mut cursor,
        };
        db.execute_batch("SAVEPOINT observe")?;
        let ok = if let Some(p) = path {
            reader.file(&p, &cli, &id).is_ok()
        } else if let Some(messages) = discovery.database(&cli) {
            usage::messages(messages, &id, reader.cursor.offset, |at, event| {
                reader.observe(at, event)
            })
            .map(|offset| reader.cursor.offset = offset)
            .is_ok()
        } else {
            false
        };
        if !ok {
            db.execute_batch("ROLLBACK TO observe; RELEASE observe")?;
            count[1] += 1;
            continue;
        }
        db.execute_batch("RELEASE observe")?;
        if cursor.gaps
            || cursor.pending
            || !cursor.open_calls.is_empty()
            || !discovery.complete(&cli)
        {
            count[2] += 1
        }
        db.execute(
            "UPDATE sources SET cursor=? WHERE source=?",
            params![serde_json::to_string(&cursor)?, source],
        )?;
    }
    classify(db, holders)?;
    Ok(json!(counts))
}

struct Reader<'a> {
    db: &'a Connection,
    source: &'a str,
    since: u64,
    cursor: &'a mut Cursor,
}

impl Reader<'_> {
    fn save(
        &self,
        event: &str,
        at: u64,
        counts: [Option<u64>; 4],
        noncached: Option<u64>,
    ) -> Result<()> {
        if at < self.since {
            return Ok(());
        }
        let [input, read, write, output] = counts;
        if counts
            .into_iter()
            .flatten()
            .chain(noncached)
            .any(|n| n > i64::MAX as u64)
            || at > i64::MAX as u64
        {
            return Err("invalid usage".into());
        }
        let sql = |n: u64| n as i64;
        self.db.prepare_cached("INSERT INTO events VALUES(?,?,?,?,?,?,?,?,?,?) ON CONFLICT(source,event) DO UPDATE SET
            at=excluded.at,provider=excluded.provider,model=excluded.model,input=excluded.input,read=excluded.read,
            write=excluded.write,output=excluded.output,noncached=excluded.noncached WHERE excluded.at>=events.at")?
            .execute(params![self.source,event,at as i64,self.cursor.provider,self.cursor.model,input.map(sql),read.map(sql),write.map(sql),output.map(sql),noncached.map(sql)])?;
        Ok(())
    }

    fn file(&mut self, path: &Path, cli: &str, id: &str) -> Result<()> {
        let mut file = storage::open_regular(path, false)?;
        let len = file.metadata()?.len();
        if len < self.cursor.offset {
            self.cursor.offset = 0;
            self.cursor.skip_record()
        }
        file.seek(SeekFrom::Start(self.cursor.offset))?;
        let mut stream = BufReader::new(file.take(len - self.cursor.offset));
        let mut line = Vec::new();
        loop {
            line.clear();
            let n = stream.read_until(b'\n', &mut line)?;
            if n == 0 {
                break;
            }
            if !line.ends_with(b"\n") {
                self.cursor.pending = true;
                break;
            }
            self.cursor.offset += n as u64;
            let Ok(v) = serde_json::from_slice::<Value>(&line) else {
                self.cursor.skip_record();
                continue;
            };
            let event = usage::record(cli, id, &v)?;
            match event {
                Record::Skip => continue,
                Record::Gap => {
                    self.cursor.skip_record();
                    continue;
                }
                Record::Model(model) => {
                    self.cursor.model = model;
                    continue;
                }
                Record::Provider(provider) => {
                    self.cursor.provider = provider;
                    continue;
                }
                _ => {}
            }
            let Some(at) = v["timestamp"].as_str().and_then(millis) else {
                self.cursor.skip_record();
                continue;
            };
            self.observe(at, event)?;
        }
        Ok(())
    }

    fn observe(&mut self, at: u64, event: Record) -> Result<()> {
        match event {
            Record::Cumulative(counts) => self.cumulative(at, counts),
            Record::Message {
                key,
                model,
                provider,
                counts,
                gap,
            } => {
                self.cursor.gaps |= gap;
                self.cursor.provider = provider;
                self.cursor.model = model;
                self.save(
                    &storage::digest(key.as_bytes()),
                    at,
                    counts,
                    subtotal(counts),
                )
            }
            Record::Messages { call, rows, gap } => {
                if let Some(call) = call {
                    self.cursor.open_calls.remove(&call);
                }
                for (key, model, provider, counts) in rows {
                    self.cursor.provider = provider;
                    self.cursor.model = model;
                    self.save(
                        &storage::digest(key.as_bytes()),
                        at,
                        counts,
                        subtotal(counts),
                    )?;
                }
                if gap {
                    self.cursor.gaps = true;
                }
                Ok(())
            }
            Record::SubagentStarted(call) => {
                self.cursor.open_calls.insert(call);
                Ok(())
            }
            _ => Err("expected usage".into()),
        }
    }

    fn cumulative(&mut self, at: u64, sample: Counts) -> Result<()> {
        let old = self.cursor.high;
        let next = std::array::from_fn(|n| sample[n].unwrap_or(old[n]));
        if next.iter().zip(old).any(|(a, b)| *a < b) {
            self.cursor.gaps = true;
            return Ok(());
        }
        if next == old {
            // An equal reading may be a replay from before a skipped record: it re-arms no baseline.
            for (missing, value) in self.cursor.missing.iter_mut().zip(sample) {
                *missing |= value.is_none();
            }
            return Ok(());
        }
        let [input, read, write, output] = std::array::from_fn(|n| {
            rules::comparable_counter(
                old[n],
                next[n],
                !self.cursor.missing[n],
                sample[n].is_some(),
            )
            .then(|| rules::token_delta(old[n], next[n]))
        });
        self.cursor.high = next;
        self.cursor.missing = sample.map(|v| v.is_none());
        let net = input
            .zip(read)
            .filter(|(i, r)| i >= r)
            .map(|(i, r)| rules::fresh_input(i, r));
        let fresh = net
            .zip(write)
            .filter(|(n, w)| n >= w)
            .map(|(n, w)| rules::fresh_input(n, w));
        self.cursor.gaps |= net.is_none() || output.is_none();
        self.save(&format!("{next:?}"), at, [fresh, read, write, output], net)
    }
}

fn subtotal([input, _, write, _]: [Option<u64>; 4]) -> Option<u64> {
    match (input, write) {
        (None, None) => None,
        _ => Some(
            input
                .unwrap_or_default()
                .saturating_add(write.unwrap_or_default()),
        ),
    }
}

#[test]
fn an_open_subagent_call_is_cleared_only_by_its_reported_result() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = super::database(dir.path())?;
    db.execute("INSERT INTO sources VALUES('test','cli',NULL)", [])?;
    let mut cursor = Cursor::default();
    let mut reader = Reader {
        db: &db,
        source: "test",
        since: 0,
        cursor: &mut cursor,
    };
    reader.observe(100, Record::SubagentStarted("call-one".into()))?;
    assert!(reader.cursor.open_calls.contains("call-one"));
    reader.observe(
        101,
        Record::Messages {
            call: Some("call-one".into()),
            rows: vec![(
                "response".into(),
                "model".into(),
                "provider".into(),
                [Some(1), Some(0), Some(0), Some(1)],
            )],
            gap: false,
        },
    )?;
    assert!(reader.cursor.open_calls.is_empty());
    Ok(())
}

#[test]
fn missing_read_at_period_boundary_cannot_charge_old_input() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = super::database(dir.path())?;
    db.execute("INSERT INTO sources VALUES('test','cli',NULL)", [])?;
    let mut cursor = Cursor::default();
    let mut reader = Reader {
        db: &db,
        source: "test",
        since: 100,
        cursor: &mut cursor,
    };
    reader.cumulative(50, [Some(100), None, None, Some(7)])?;
    reader.cumulative(101, [Some(140), Some(60), None, Some(9)])?;
    let row = db.query_row("SELECT noncached,output FROM events", [], |r| {
        Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, i64>(1)?))
    })?;
    assert_eq!(row, (None, 2));
    reader.since = 102;
    let path = dir.path().join("usage");
    let sample = |timestamp: &str, output| json!({"timestamp": timestamp, "type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"output_tokens":output}}}});
    let at = "1970-01-01T00:00:00.102Z";
    std::fs::write(
        &path,
        format!(
            "{}\n{}\n{}\n",
            sample("invalid", 15),
            sample(at, 39),
            sample(at, 42)
        ),
    )?;
    let cumulative = |id: &&str| {
        matches!(
            usage::record(id, "test", &sample(at, 1)),
            Ok(Record::Cumulative(_))
        )
    };
    let cli = ac_agents::ids()
        .find(cumulative)
        .ok_or("no cumulative adapter")?;
    reader.file(&path, cli, "test")?;
    let sum: i64 = db.query_row("SELECT sum(output) FROM events WHERE at >= 102", [], |r| {
        r.get(0)
    })?;
    assert_eq!(sum, 3);
    use std::io::Write;
    let mut log = std::fs::OpenOptions::new().append(true).open(&path)?;
    let later = "1970-01-01T00:00:00.103Z";
    let replay = [sample("invalid", 60), sample(at, 42), sample(later, 70)];
    writeln!(log, "{}\n{}\n{}", replay[0], replay[1], replay[2])?;
    reader.file(&path, cli, "test")?;
    let sum: i64 = db.query_row("SELECT sum(output) FROM events WHERE at >= 102", [], |r| {
        r.get(0)
    })?;
    assert_eq!(sum, 3);
    Ok(())
}
