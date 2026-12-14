use super::{Connection, Path, Result, Value, json, params, rules, storage};
use ac_agents::usage::{self, Counts, Record, Sessions};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
};

fn registered(root: &Path) -> Result<Sessions> {
    let journal = storage::read_database(&root.join("journal.sqlite3"))?;
    let mut stmt = journal.prepare("WITH roles AS (
      SELECT session, value AS capability FROM workspace_grants, json_each(document,'$.capabilities')
      UNION SELECT session,'manage' FROM workspace_commissions WHERE role='main'
      UNION SELECT value,'manage' FROM workspace_commissions,json_each(document,'$.sessions') WHERE role='main')
      SELECT s.document->>'engine',s.document->>'provider_session',
      EXISTS(SELECT 1 FROM roles WHERE session=s.id AND capability='manage'),
      EXISTS(SELECT 1 FROM roles WHERE session=s.id AND capability='work')
      FROM workspace_sessions s WHERE s.document->>'provider_session' IS NOT NULL")?;
    let mut rows = stmt.query([])?;
    let mut sessions = Sessions::new();
    while let Some(r) = rows.next()? {
        let cli: String = r.get(0)?;
        if matches!(cli.as_str(), "watch" | "systemd") {
            continue;
        }
        let session = sessions.entry((cli, r.get(1)?)).or_default();
        session.main |= r.get::<_, bool>(2)?;
        session.work |= r.get::<_, bool>(3)?;
    }
    Ok(sessions)
}

#[derive(Default, Serialize, Deserialize)]
struct Cursor {
    offset: u64,
    high: [u64; 4],
    missing: [bool; 4],
    model: String,
    provider: String,
    gaps: bool,
    #[serde(skip)]
    pending: bool,
}

pub(super) fn collect(db: &Connection, root: &Path, home: &Path, since: u64) -> Result<Value> {
    let mut sessions = registered(root)?;
    let discovery = usage::discover(&mut sessions, home);
    let mut counts = BTreeMap::<String, [usize; 3]>::new();
    for ((cli, id), s) in sessions {
        let source = storage::digest(format!("{cli}\0{id}").as_bytes());
        let role = rules::usage_role(s.child, s.main, s.work);
        let saved: Option<String> = db.query_row(
            "INSERT INTO sources VALUES(?,?,?,NULL) ON CONFLICT(source)
             DO UPDATE SET role=excluded.role RETURNING cursor",
            params![source, cli, serde_json::to_value(role)?.as_str()],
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
        let ok = if let Some(p) = s.path {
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
        let count = counts.entry(cli.clone()).or_default();
        count[0] += 1;
        if !ok {
            db.execute_batch("ROLLBACK TO observe; RELEASE observe")?;
            count[1] += 1;
            continue;
        }
        db.execute_batch("RELEASE observe")?;
        if cursor.gaps || cursor.pending || !discovery.complete(&cli) {
            count[2] += 1
        }
        db.execute(
            "UPDATE sources SET cursor=? WHERE source=?",
            params![serde_json::to_string(&cursor)?, source],
        )?;
    }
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
            self.cursor.gaps = true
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
                self.cursor.gaps = true;
                continue;
            };
            let event = usage::record(cli, id, &v)?;
            match event {
                Record::Skip => continue,
                Record::Gap => {
                    self.cursor.gaps = true;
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
            let Some(at) = v["timestamp"]
                .as_str()
                .and_then(crate::workspace::task_time::timestamp)
                .and_then(|t| u64::try_from(t.unix_timestamp_nanos() / 1_000_000).ok())
            else {
                self.cursor.gaps = true;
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
            } => {
                self.cursor.provider = provider;
                self.cursor.model = model;
                self.save(
                    &storage::digest(key.as_bytes()),
                    at,
                    counts,
                    subtotal(counts),
                )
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
        if next == old {
            return Ok(());
        }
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
fn missing_read_at_period_boundary_cannot_charge_old_input() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = super::database(dir.path())?;
    db.execute("INSERT INTO sources VALUES('test','cli','main',NULL)", [])?;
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
    Ok(())
}
