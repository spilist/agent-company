use super::{millis, timestamp};
use rusqlite::Connection;

#[derive(Clone, Debug, serde::Serialize)]
pub(crate) struct Terminal {
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    failed_at: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    retry_after_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    after_seq: Option<u64>,
}

fn plain(kind: &'static str) -> Terminal {
    Terminal {
        kind,
        failed_at: None,
        retry_after_ms: None,
        after_seq: None,
    }
}

pub(super) fn read(db: &Connection, id: &str, created: u64, end: u64) -> Terminal {
    latest(db, id, created, end).unwrap_or_else(|| plain("unknown"))
}

fn latest(db: &Connection, id: &str, created: u64, end: u64) -> Option<Terminal> {
    if !db.table_exists(None, "session_message").ok()? || !db.column_exists(None, "session_v2", "idle_outcome").ok()? {
        return Some(plain("unsupported"));
    }
    let summary: String = db
        .query_row("SELECT idle_outcome FROM session_v2 WHERE id=?1", [id], |row| {
            row.get(0)
        })
        .ok()?;
    if end > crate::now_ms() {
        return None;
    }
    let mut query = db
        .prepare(
            "SELECT seq, time_created, json_extract(data,'$.outcome'), json_extract(data,'$.error.type'),
         json_extract(data,'$.error.status'), json_extract(data,'$.error.retryAfterMs')
         FROM (SELECT seq,time_created,CASE WHEN json_valid(data) THEN data END AS data
               FROM session_message WHERE session_id=?1 AND type='idle' ORDER BY seq DESC LIMIT 16)
         ORDER BY seq DESC",
        )
        .ok()?;
    let rows = query.query([id]).ok()?;
    idle_chain(db, id, rows, created..=end, &summary)
}

fn idle_chain(
    db: &Connection,
    id: &str,
    mut rows: rusqlite::Rows<'_>,
    lifetime: std::ops::RangeInclusive<u64>,
    summary: &str,
) -> Option<Terminal> {
    let mut newer = None;
    while let Some(row) = rows.next().ok()? {
        let seq = timestamp(row, 0)??;
        let at = millis(timestamp(row, 1)??);
        if !lifetime.contains(&at) || newer.is_some_and(|(n, t)| seq >= n || at > t) {
            return None;
        }
        let outcome: String = row.get(2).ok()?;
        if newer.is_none() && (at != *lifetime.end() || outcome != summary) {
            return None;
        }
        if matches!(outcome.as_str(), "succeeded" | "interrupted") {
            return Some(plain(if newer.is_some() { "no_route" } else { "resolved" }));
        }
        if outcome != "failed" {
            return None;
        }
        let error: String = row.get(3).ok()?;
        if error == "provider.no-route" {
            newer = Some((seq, at));
            continue;
        }
        return failure(db, id, row, &error, (seq, at));
    }
    newer.map(|_| plain("no_route"))
}

fn failure(db: &Connection, id: &str, row: &rusqlite::Row<'_>, error: &str, (seq, at): (u64, u64)) -> Option<Terminal> {
    let kind = match (error, timestamp(row, 4)?) {
        ("provider.go-limit", Some(429)) => "go_limit",
        ("provider.free-limit", Some(429)) => "free_limit",
        ("provider.rate-limit", Some(429)) => "rate_limit",
        _ => "other",
    };
    let after_seq = if matches!(kind, "go_limit" | "free_limit") {
        let resolved: i64 = db
            .query_row(
                "SELECT COALESCE(MAX(seq),-1) FROM session_message
                 WHERE session_id=?1 AND type='idle' AND seq<?2
                 AND CASE WHEN json_valid(data) THEN json_extract(data,'$.outcome') END IN ('succeeded','interrupted')",
                rusqlite::params![id, i64::try_from(seq).ok()?],
                |row| row.get(0),
            )
            .ok()?;
        Some(u64::try_from(resolved.checked_add(1)?).ok()?)
    } else {
        None
    };
    Some(Terminal {
        after_seq,
        kind,
        failed_at: Some(at),
        retry_after_ms: timestamp(row, 5)?,
    })
}

#[cfg(test)]
mod tests {
    use super::super::current;
    use rusqlite::Connection;
    use serde_json::{Value, json};

    fn add(db: &Connection, seq: i64, data: Value) {
        db.execute("UPDATE session_v2 SET time_idle=?1", [seq]).unwrap();
        db.execute(
            "INSERT INTO session_message VALUES ('a','idle',?1,?1,?2)",
            rusqlite::params![seq, data.to_string()],
        )
        .unwrap();
    }

    fn limit(kind: &str, retry: u64) -> Value {
        json!({"outcome":"failed","error":{"type":kind,"status":429,"retryAfterMs":retry,"message":"private","body":"private"}})
    }

    #[test]
    fn only_the_unresolved_chain_survives_reopening() {
        let path = std::env::temp_dir().join(format!("terminal-{}.db", std::process::id()));
        let db = Connection::open(&path).unwrap();
        db.execute_batch("CREATE TABLE session_v2(id,directory,parent_id,time_archived,time_created,time_busy,time_idle,idle_outcome);
        INSERT INTO session_v2 VALUES('a','slot',NULL,NULL,500,600,1200,'failed');
        CREATE TABLE session_message(session_id,type,seq,time_created,data);").unwrap();
        let terminal = || {
            let reader = Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
            crate::daemon::observed_task(current(&reader, "slot", 500).unwrap())["terminal"].clone()
        };
        check_reopened_limit(&db, terminal);
        db.execute_batch(
            "UPDATE session_v2 SET time_busy=600; INSERT INTO session_message VALUES('a','idle',1132,1132,'invalid');",
        )
        .unwrap();
        assert_eq!(terminal(), json!({"kind":"unknown"}));
        add(&db, 1142, limit("provider.rate-limit", 200));
        assert_eq!(terminal()["kind"], "rate_limit");
        add(&db, 1143, limit("provider.free-limit", 200));
        assert_eq!(terminal()["kind"], "free_limit");
        add(&db, 1144, json!({"outcome":"succeeded"}));
        db.execute_batch("UPDATE session_v2 SET idle_outcome='succeeded'")
            .unwrap();
        assert_eq!(terminal(), json!({"kind":"resolved"}));
        db.execute_batch("DROP TABLE session_message").unwrap();
        assert_eq!(terminal(), json!({"kind":"unsupported"}));
        std::fs::remove_file(path).unwrap();
    }

    fn check_reopened_limit(db: &Connection, terminal: impl Fn() -> Value) {
        add(db, 1120, limit("provider.go-limit", 16639000));
        assert_eq!(terminal()["after_seq"], 0);
        add(db, 1122, json!({"outcome":"succeeded"}));
        add(
            db,
            1134,
            json!({"outcome":"failed","error":{"type":"provider.no-route"}}),
        );
        assert_eq!(terminal(), json!({"kind":"no_route"}));
        add(db, 1128, limit("provider.go-limit", 16628000));
        assert_eq!(terminal(), json!({"kind":"unknown"}));
        db.execute_batch("UPDATE session_v2 SET time_idle=1135").unwrap();
        assert_eq!(terminal(), json!({"kind":"unknown"}));
        db.execute_batch("UPDATE session_v2 SET time_idle=1134").unwrap();
        db.execute_batch(
            "INSERT INTO session_message VALUES ('b','idle',1140,1140,'invalid'),('a','user',1141,1141,'invalid');",
        )
        .unwrap();
        for _ in 0..2 {
            assert_eq!(
                terminal(),
                json!({"kind":"go_limit","failed_at":1128,"retry_after_ms":16628000,"after_seq":1123})
            );
        }
        db.execute_batch("UPDATE session_v2 SET idle_outcome='succeeded'")
            .unwrap();
        assert_eq!(terminal(), json!({"kind":"unknown"}));
        db.execute_batch("UPDATE session_v2 SET idle_outcome='failed', time_busy=1201")
            .unwrap();
        assert!(terminal().is_null());
    }
}
