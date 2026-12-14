use super::{Connection, Path, Result, Value, json, params, rules, storage};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::PathBuf,
};

#[derive(Default)]
struct Session {
    main: bool,
    work: bool,
    child: bool,
    path: Option<PathBuf>,
}
type Sessions = BTreeMap<(String, String), Session>;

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

fn descendants(db: &Connection, sessions: &mut Sessions, cli: &str, sql: &str) -> Result<()> {
    let mut stmt = db.prepare(sql)?;
    let mut pending: Vec<_> = sessions.keys().filter(|(c, _)| c == cli).cloned().collect();
    while let Some((_, id)) = pending.pop() {
        for child in stmt.query_map([id], |r| r.get::<_, String>(0))? {
            let key = (cli.to_owned(), child?);
            let session = sessions.entry(key.clone()).or_default();
            if !session.child {
                session.child = true;
                pending.push(key)
            }
        }
    }
    Ok(())
}

fn codex(sessions: &mut Sessions, home: &Path) -> Result<()> {
    let mut vars =
        ac_agents::Vars::from([(std::ffi::OsString::from("HOME"), home.as_os_str().into())]);
    if let Some(path) = std::env::var_os("CODEX_HOME") {
        vars.insert("CODEX_HOME".into(), path);
    }
    let db = ac_agents::codex_state(&vars)?;
    let edges = descendants(
        &db,
        sessions,
        "codex",
        "SELECT child_thread_id FROM thread_spawn_edges WHERE parent_thread_id=?",
    );
    let mut paths = db.prepare("SELECT rollout_path FROM threads WHERE id=?")?;
    for ((cli, id), s) in sessions {
        if cli == "codex" {
            s.path = paths
                .query_row([id], |r| r.get::<_, String>(0))
                .optional()?
                .map(PathBuf::from);
        }
    }
    edges
}

fn claude(sessions: &mut Sessions, home: &Path) -> Result<()> {
    let dir = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".claude"));
    for project in fs::read_dir(dir.join("projects"))? {
        let project = project?;
        if !project.file_type()?.is_dir() {
            continue;
        }
        for entry in fs::read_dir(project.path())? {
            let path = entry?.path();
            if path.extension().is_none_or(|ext| ext != "jsonl") {
                continue;
            }
            let Some(id) = path.file_stem().and_then(|v| v.to_str()) else {
                continue;
            };
            let Some(s) = sessions.get_mut(&("claude".into(), id.into())) else {
                continue;
            };
            s.path = Some(path.clone());
            let folder = path.with_extension("").join("subagents");
            if !folder.is_dir() {
                continue;
            }
            for sub in fs::read_dir(folder)? {
                let file = sub?.path();
                if file.extension().is_some_and(|ext| ext == "jsonl") {
                    let key = format!(
                        "{id}/{}",
                        file.file_name().unwrap_or_default().to_string_lossy()
                    );
                    sessions.insert(
                        ("claude".into(), key),
                        Session {
                            child: true,
                            path: Some(file),
                            ..Default::default()
                        },
                    );
                }
            }
        }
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
    #[serde(skip)]
    pending: bool,
}

pub(super) fn collect(db: &Connection, root: &Path, home: &Path, since: u64) -> Result<Value> {
    let mut sessions = registered(root)?;
    let codex_ok = codex(&mut sessions, home).is_ok();
    let claude_ok = claude(&mut sessions, home).is_ok();
    let path = std::env::var_os("OPENCODE_DB")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share/opencode/opencode.db"));
    let open = storage::read_database(&path).ok();
    let open_ok = open.as_ref().is_some_and(|db| {
        descendants(
            db,
            &mut sessions,
            "opencode",
            "SELECT id FROM session WHERE parent_id=?",
        )
        .is_ok()
    });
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
        let ok = match cli.as_str() {
            "codex" | "claude" => s.path.is_some_and(|p| reader.file(&p, &cli, &id).is_ok()),
            "opencode" => open
                .as_ref()
                .is_some_and(|o| reader.open_code(o, &id).is_ok()),
            _ => false,
        };
        let count = counts.entry(cli.clone()).or_default();
        count[0] += 1;
        if !ok {
            db.execute_batch("ROLLBACK TO observe; RELEASE observe")?;
            count[1] += 1;
            continue;
        }
        db.execute_batch("RELEASE observe")?;
        if cursor.gaps
            || cursor.pending
            || !match cli.as_str() {
                "codex" => codex_ok,
                "claude" => claude_ok,
                _ => open_ok,
            }
        {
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

fn label(v: &Value) -> String {
    v.as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 100
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-/:".contains(&b))
        })
        .unwrap_or("unknown")
        .to_owned()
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
            let p = &v["payload"];
            if cli == "codex" && v["type"] == "session_meta" {
                if p["id"] != id {
                    return Err("session mismatch".into());
                }
                self.cursor.provider = label(&p["model_provider"]);
                continue;
            }
            if cli == "codex" && v["type"] == "turn_context" {
                self.cursor.model = label(&p["model"]);
                continue;
            }
            let is_codex = cli == "codex"
                && v["type"] == "event_msg"
                && p["type"] == "token_count"
                && !p["info"].is_null();
            if !is_codex && !(cli == "claude" && v["type"] == "assistant") {
                continue;
            }
            let Some(at) = v["timestamp"]
                .as_str()
                .and_then(crate::workspace::task_time::timestamp)
                .and_then(|t| u64::try_from(t.unix_timestamp_nanos() / 1_000_000).ok())
            else {
                self.cursor.gaps = true;
                continue;
            };
            if is_codex {
                self.cumulative(at, &p["info"]["total_token_usage"])?;
            } else {
                let m = &v["message"];
                if v["sessionId"] != id.split('/').next().unwrap_or_default()
                    || !m["id"].is_string()
                {
                    self.cursor.gaps = true;
                    continue;
                }
                self.cursor.model = label(&m["model"]);
                self.cursor.provider = "anthropic".into();
                let u = &m["usage"];
                let counts = [
                    "input_tokens",
                    "cache_read_input_tokens",
                    "cache_creation_input_tokens",
                    "output_tokens",
                ]
                .map(|k| u[k].as_u64());
                let key = storage::digest(format!("{}:{}", v["requestId"], m["id"]).as_bytes());
                self.save(&key, at, counts, subtotal(counts))?;
            }
        }
        Ok(())
    }

    fn cumulative(&mut self, at: u64, u: &Value) -> Result<()> {
        let sample = [
            "input_tokens",
            "cached_input_tokens",
            "cache_write_input_tokens",
            "output_tokens",
        ]
        .map(|k| u[k].as_u64());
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

    fn open_code(&mut self, db: &Connection, id: &str) -> Result<()> {
        db.query_row("SELECT 1 FROM session WHERE id=?", [id], |_| Ok(()))?;
        let mut stmt = db.prepare("SELECT id,time_updated,data FROM message WHERE session_id=? AND time_updated>=? ORDER BY time_updated")?;
        let mut rows = stmt.query(params![id, self.cursor.offset as i64])?;
        while let Some(r) = rows.next()? {
            let updated = u64::try_from(r.get::<_, i64>(1)?)?;
            let m: Value = serde_json::from_str(&r.get::<_, String>(2)?)?;
            if m["role"] == "assistant" {
                let u = &m["tokens"];
                self.cursor.provider = label(&m["providerID"]);
                self.cursor.model = label(&m["modelID"]);
                let counts = [
                    u["input"].as_u64(),
                    u["cache"]["read"].as_u64(),
                    u["cache"]["write"].as_u64(),
                    u["output"].as_u64(),
                ];
                self.save(
                    &storage::digest(r.get::<_, String>(0)?.as_bytes()),
                    m["time"]["completed"].as_u64().unwrap_or({
                        if updated >= 100_000_000_000_000 {
                            updated / 1000
                        } else {
                            updated
                        }
                    }),
                    counts,
                    subtotal(counts),
                )?;
            }
            self.cursor.offset = updated;
        }
        Ok(())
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
    db.execute("INSERT INTO sources VALUES('test','codex','main',NULL)", [])?;
    let mut cursor = Cursor::default();
    let mut reader = Reader {
        db: &db,
        source: "test",
        since: 100,
        cursor: &mut cursor,
    };
    reader.cumulative(50, &json!({"input_tokens":100,"output_tokens":7}))?;
    reader.cumulative(
        101,
        &json!({"input_tokens":140,"cached_input_tokens":60,"output_tokens":9}),
    )?;
    let row = db.query_row("SELECT noncached,output FROM events", [], |r| {
        Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, i64>(1)?))
    })?;
    assert_eq!(row, (None, 2));
    Ok(())
}
