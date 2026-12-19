use super::Binding;
use rusqlite::{Connection, OpenFlags};

impl Binding {
    /// Whether this OpenCode login's shared local database records a typed free-limit 429
    /// on the current UTC day. Unknown or unreadable evidence stays false.
    pub fn free_exhausted_today(&self, now_ms: u64) -> bool {
        if self.agent != "opencode" {
            return false;
        }
        let path = self.home.join(".local/share/opencode/opencode.db");
        let Ok(db) = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY) else {
            return false;
        };
        let _ = db.busy_timeout(std::time::Duration::ZERO);
        if !db.table_exists(None, "session_message").unwrap_or(false) {
            return false;
        }
        let (Ok(day_start), Ok(now)) = (
            i64::try_from(now_ms.saturating_sub(now_ms % 86_400_000)),
            i64::try_from(now_ms),
        ) else {
            return false;
        };
        db.query_row(
            "SELECT EXISTS(SELECT 1 FROM session_message
             WHERE type='idle'
               AND CASE WHEN time_created >= 100000000000000
                        THEN time_created / 1000 ELSE time_created END BETWEEN ?1 AND ?2
               AND json_valid(data)
               AND json_extract(data,'$.outcome')='failed'
               AND json_extract(data,'$.error.type')='provider.free-limit'
               AND json_extract(data,'$.error.status')=429)",
            [day_start, now],
            |row| row.get::<_, i64>(0),
        )
        .is_ok_and(|found| found != 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn free_exhaustion_today_requires_typed_429_in_the_current_utc_day() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join(".local/share/opencode");
        std::fs::create_dir_all(&data).unwrap();
        let db = Connection::open(data.join("opencode.db")).unwrap();
        db.execute_batch(
            "CREATE TABLE credential(integration_id TEXT, active INTEGER, value TEXT);
             CREATE TABLE session_message(id TEXT, session_id TEXT, type TEXT, seq INTEGER,
               time_created INTEGER, time_updated INTEGER, data TEXT);",
        )
        .unwrap();
        let binding = Binding {
            agent: "opencode".into(),
            account: "go:test".into(),
            home: dir.path().into(),
            config: None,
            executable: None,
            path: None,
            opencode_db: true,
            route: None,
            own_sign_in_chosen: false,
        };
        let day = 86_400_000u64;
        let now = day * 20_000 + 1_000;
        let add = |at: u64, data: Value| {
            db.execute(
                "INSERT INTO session_message VALUES('m','s','idle',1,?1,?1,?2)",
                rusqlite::params![at as i64, data.to_string()],
            )
            .unwrap();
        };
        assert!(!binding.free_exhausted_today(now));
        add(
            now - day,
            json!({"outcome":"failed","error":{"type":"provider.free-limit","status":429}}),
        );
        assert!(!binding.free_exhausted_today(now), "yesterday is not today");
        add(
            now,
            json!({"outcome":"failed","error":{"type":"provider.rate-limit","status":429}}),
        );
        assert!(!binding.free_exhausted_today(now));
        add(
            now * 1000,
            json!({"outcome":"failed","error":{"type":"provider.free-limit","status":429}}),
        );
        assert!(
            binding.free_exhausted_today(now),
            "microsecond timestamps count"
        );
        db.execute("DELETE FROM session_message", []).unwrap();
        add(
            (now - day) * 1000,
            json!({"outcome":"failed","error":{"type":"provider.free-limit","status":429}}),
        );
        assert!(
            !binding.free_exhausted_today(now),
            "yesterday in microseconds is not today"
        );
        add(
            now,
            json!({"outcome":"failed","error":{"type":"provider.free-limit","status":429}}),
        );
        assert!(binding.free_exhausted_today(now));
        db.execute(
            "INSERT INTO session_message VALUES('bad','s','idle',2,?1,?1,'not json')",
            [now as i64],
        )
        .unwrap();
        assert!(binding.free_exhausted_today(now));
        db.execute("DELETE FROM session_message WHERE id != 'bad'", [])
            .unwrap();
        assert!(
            !binding.free_exhausted_today(now),
            "malformed JSON is not evidence"
        );
        add(
            now,
            json!({"outcome":"failed","error":{"type":"provider.free-limit","status":429}}),
        );
        let legacy = Binding {
            opencode_db: false,
            ..serde_json::from_value(json!({
                "agent":"opencode","account":"go:test","home":dir.path()
            }))
            .unwrap()
        };
        assert!(
            legacy.free_exhausted_today(now),
            "legacy auth.json logins share the same evidence"
        );
        assert!(!binding.free_exhausted_today(now + day));
        db.execute("DROP TABLE session_message", []).unwrap();
        assert!(
            !binding.free_exhausted_today(now),
            "missing schema is not evidence"
        );
        drop(db);
        std::fs::remove_file(data.join("opencode.db")).unwrap();
        assert!(
            !binding.free_exhausted_today(now),
            "missing database is not evidence"
        );
    }
}
