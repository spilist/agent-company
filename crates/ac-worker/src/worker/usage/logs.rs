use super::{Connection, Path, Result, Value, json, params, rules, storage};
use ac_agents::usage::{self, Counts, Record, Sessions, Spans};
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
};

#[path = "logs_cursor.rs"]
mod cursor;
use cursor::Cursor;

/// Unix milliseconds of a journal or log timestamp, parsed the same way for both.
fn millis(text: &str) -> Option<u64> {
    crate::task_time::timestamp(text)
        .and_then(|t| u64::try_from(t.unix_timestamp_nanos() / 1_000_000).ok())
}

/// Main tenures come from the delivery bind history and work from grants, each
/// timed by its own receipt or record. Enrollment and manage grants hold no role.
fn registered(root: &Path) -> Result<Sessions> {
    let journal = storage::read_database(&root.join("journal.sqlite3"))?;
    crate::main_history::ensure(&journal)?;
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

pub(super) type Holders = BTreeMap<String, (usage::Session, bool)>;

fn subagent_source(source: &str) -> String {
    storage::digest(format!("{source}\0subagent").as_bytes())
}

fn holds(spans: &Spans, at: u64) -> bool {
    spans
        .iter()
        .any(|(start, finish)| rules::held_at(*start, at, *finish))
}

/// Classifies every stored event at read time, so a late bind or revocation is
/// reflected on the next read and no stored role can go stale.
pub(super) fn classify(db: &Connection, holders: Holders) -> Result<()> {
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

fn load_sources(db: &Connection) -> Result<BTreeMap<String, (String, Option<String>)>> {
    let mut stmt = db.prepare("SELECT source, cli, cursor FROM sources")?;
    let mut rows = stmt.query([])?;
    let mut saved = BTreeMap::new();
    while let Some(row) = rows.next()? {
        saved.insert(
            row.get::<_, String>(0)?,
            (row.get::<_, String>(1)?, row.get::<_, Option<String>>(2)?),
        );
    }
    Ok(saved)
}

pub(super) fn collect(
    db: &Connection,
    root: &Path,
    home: &Path,
    since: u64,
    refresh: bool,
) -> Result<(Value, Holders)> {
    let saved_sources = load_sources(db)?;
    let mut sessions = registered(root)?;
    for ((cli, id), session) in &mut sessions {
        if cli != "pi" {
            continue;
        }
        let source = storage::digest(format!("{cli}\0{id}").as_bytes());
        if let Some((_, Some(raw))) = saved_sources.get(&source)
            && let Ok(cursor) = serde_json::from_str::<Cursor>(raw)
        {
            session.known = cursor.known_file();
        }
    }
    let discovery = usage::discover(&mut sessions, home);
    let mut counts = BTreeMap::<String, [usize; 3]>::new();
    let mut holders = Holders::new();
    for ((cli, id), mut session) in sessions {
        let digest = |id: &str| storage::digest(format!("{cli}\0{id}").as_bytes());
        let source = digest(&id);
        let path = session.path.take();
        session.starter = session.starter.as_deref().map(digest);
        let complete = discovery.complete(&cli);
        holders.insert(source.clone(), (session, complete));
        if cli == "pi" {
            holders.insert(
                subagent_source(&source),
                (
                    usage::Session {
                        child: true,
                        starter: Some(source.clone()),
                        ..Default::default()
                    },
                    complete,
                ),
            );
        }
        let count = counts.entry(cli.clone()).or_default();
        count[0] += 1;
        if !refresh {
            count[2] += 1;
            continue;
        }
        let existing = saved_sources.get(&source);
        let saved_cursor = existing.and_then(|(_, c)| c.as_deref());
        let mut cursor: Cursor = saved_cursor
            .map(serde_json::from_str)
            .transpose()?
            .unwrap_or_default();
        let opened = path
            .as_deref()
            .map(|p| (p, usage::open_regular_fingerprint(p)));
        if let Some((p, Ok((_, _, ref fingerprint)))) = opened
            && existing.is_some_and(|(saved_cli, saved)| saved_cli == &cli && saved.is_some())
            && cursor.unchanged(p, fingerprint.as_ref())
        {
            if cursor.gaps || !cursor.open_calls.is_empty() || !discovery.complete(&cli) {
                count[2] += 1;
            }
            continue;
        }
        if existing.is_none_or(|(saved_cli, _)| saved_cli != &cli) {
            db.prepare_cached(
                "INSERT INTO sources VALUES(?,?,NULL) ON CONFLICT(source) DO UPDATE SET cli=excluded.cli",
            )?
            .execute(params![source, cli])?;
        }
        let mut reader = Reader {
            db,
            source: &source,
            since,
            cursor: &mut cursor,
        };
        db.execute_batch("SAVEPOINT observe")?;
        let ok = match opened {
            Some((p, Ok((file, meta, _)))) => reader.file_opened(p, file, meta, &cli, &id).is_ok(),
            Some((_, Err(_))) => false,
            None => discovery.database(&cli).is_some_and(|messages| {
                usage::messages(messages, &id, reader.cursor.offset, |at, event| {
                    reader.observe(at, event)
                })
                .map(|offset| reader.cursor.offset = offset)
                .is_ok()
            }),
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
        db.prepare_cached("UPDATE sources SET cursor=? WHERE source=?")?
            .execute(params![serde_json::to_string(&cursor)?, source])?;
    }
    Ok((json!(counts), holders))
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
        self.save_on(self.source, event, at, counts, noncached)
    }

    fn save_subagent(
        &self,
        event: &str,
        at: u64,
        counts: [Option<u64>; 4],
        noncached: Option<u64>,
    ) -> Result<()> {
        if at < self.since {
            return Ok(());
        }
        let child = subagent_source(self.source);
        self.db
            .prepare_cached(
                "INSERT INTO sources(source,cli,cursor)
                 SELECT ?1,cli,NULL FROM sources WHERE source=?2
                 ON CONFLICT(source) DO NOTHING",
            )?
            .execute(params![child, self.source])?;
        self.save_on(&child, event, at, counts, noncached)
    }

    fn save_on(
        &self,
        source: &str,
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
            .execute(params![source,event,at as i64,self.cursor.provider,self.cursor.model,input.map(sql),read.map(sql),write.map(sql),output.map(sql),noncached.map(sql)])?;
        Ok(())
    }

    #[cfg(test)]
    fn file(&mut self, path: &Path, cli: &str, id: &str) -> Result<()> {
        let (file, meta, _) = usage::open_regular_fingerprint(path)?;
        self.file_opened(path, file, meta, cli, id)
    }

    fn file_opened(
        &mut self,
        path: &Path,
        mut file: std::fs::File,
        meta: std::fs::Metadata,
        cli: &str,
        id: &str,
    ) -> Result<()> {
        let len = meta.len();
        self.cursor.pending = false;
        if len < self.cursor.offset || self.cursor.replaced(&meta) {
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
        self.cursor.record_file(path, &meta);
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
                opens,
            } => {
                self.cursor.gaps |= gap;
                for (call, expected) in opens {
                    self.cursor.open_calls.insert(call.clone());
                    if let Some(expected) = expected {
                        self.cursor.open_expectations.insert(call, expected);
                    }
                }
                self.cursor.provider = provider;
                self.cursor.model = model;
                self.save(
                    &storage::digest(key.as_bytes()),
                    at,
                    counts,
                    subtotal(counts),
                )
            }
            Record::Messages {
                call,
                rows,
                gap,
                result,
            } => {
                if let Some(call) = call.filter(|call| {
                    result.as_ref().is_some_and(|result| {
                        self.cursor
                            .open_expectations
                            .get(call)
                            .is_some_and(|expected| result.completes(expected))
                    })
                }) {
                    self.cursor.open_calls.remove(&call);
                    self.cursor.open_expectations.remove(&call);
                }
                for (key, model, provider, counts, row_at) in rows {
                    self.cursor.provider = provider;
                    self.cursor.model = model;
                    self.save_subagent(
                        &storage::digest(key.as_bytes()),
                        row_at.unwrap_or(at),
                        counts,
                        subtotal(counts),
                    )?;
                }
                if gap {
                    self.cursor.gaps = true;
                }
                Ok(())
            }
            Record::SubagentStarted(call, expected) => {
                let id = call.clone();
                if let Some(expected) = expected {
                    self.cursor.open_expectations.insert(id.clone(), expected);
                }
                self.cursor.open_calls.insert(id);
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

#[cfg(test)]
#[path = "logs_tests.rs"]
mod tests;
