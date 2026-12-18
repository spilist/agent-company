use super::*;
use std::time::{Duration, UNIX_EPOCH};

const ACCOUNT: &str = "go:1a40d318853e04e906f7";

fn now() -> u64 {
    UNIX_EPOCH.elapsed().unwrap().as_millis() as u64
}

fn feed(id: &str) -> Value {
    json!({"accounts":[{"id":id,"provider":"go","updated_at":now(),"windows":go_windows()}]})
}

fn fresh_through(last_fresh_ms: u64) -> Value {
    let mut reply = feed(ACCOUNT);
    reply["accounts"][0]["updated_at"] = json!(last_fresh_ms - 1_200_000);
    reply
}

pub(super) fn assert_login_refused(root: &Path, name: &str) {
    let output = try_enter(root, name);
    let files = root.join("slots/1/tree/.worker");
    for file in ["config", "seen", ".ac/entered"] {
        let missing = fs::read_to_string(files.join(file)).unwrap_err();
        assert_eq!(missing.kind(), std::io::ErrorKind::NotFound, "{file}");
    }
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.code() == Some(2) && error.contains("login does not match"),
        "{output:?}"
    );
}

// The old account still has credit when the login changes during the quota request.
pub(crate) fn swap_during_read(root: &Path, home: &Path, stand: &Overlord, name: &str) {
    let data = home.join(".local/share/opencode");
    let db = data.join("opencode.db");
    if db.exists() {
        let value = |key: &str| json!({"type":"key","key":key}).to_string();
        let write = |value: String| {
            let db = rusqlite::Connection::open(&db).unwrap();
            db.execute(
                "UPDATE credential SET value=?1 WHERE integration_id='opencode-go' AND active=1",
                [value],
            )
            .unwrap();
        };
        let original: String = rusqlite::Connection::open(&db)
            .unwrap()
            .query_row(
                "SELECT value FROM credential WHERE integration_id='opencode-go' AND active=1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let path = db.clone();
        let changed = value("another");
        stand.quota_feed(move || {
            let db = rusqlite::Connection::open(&path).unwrap();
            db.execute(
                "UPDATE credential SET value=?1 WHERE integration_id='opencode-go' AND active=1",
                [&changed],
            )
            .unwrap();
            Some(feed(ACCOUNT))
        });
        assert_login_refused(root, name);
        write(original);
        stand.quotas(feed(ACCOUNT));
    } else {
        let auth = data.join("auth.json");
        let original = fs::read(&auth).unwrap();
        let path = auth.clone();
        stand.quota_feed(move || {
            fs::write(&path, r#"{"opencode-go":{"key":"another"}}"#).unwrap();
            Some(feed(ACCOUNT))
        });
        assert_login_refused(root, name);
        fs::write(auth, original).unwrap();
        stand.quotas(feed(ACCOUNT));
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Case {
    Down,
    Lost,
    Reset,
    Expire,
    OtherAccount,
    Positive,
}

impl Case {
    pub(crate) fn select(self, stand: &Overlord) {
        match self {
            Self::Down => stand.quota_feed(|| None),
            // A reading with ten seconds left must still qualify for listing.
            Self::Expire => stand.quota_feed(|| Some(fresh_through(now() + 10_000))),
            _ => stand.quotas(feed(ACCOUNT)),
        }
    }

    pub(crate) fn before_entry(self, root: &Path, stand: &Overlord, record: &Value) {
        let listed = !matches!(self, Self::Down);
        assert_eq!(record["go_fallback"], listed, "{self:?}");
        match self {
            Self::Lost => stand.quota_feed(|| None),
            // Each reply crosses just one limit. A clock read before the request admits Go.
            Self::Reset | Self::Expire => stand.quota_feed(move || {
                let next_second = now() / 1000 + 1;
                let deadline_ms = next_second * 1000;
                let reply = if matches!(self, Self::Expire) {
                    fresh_through(deadline_ms)
                } else {
                    let mut reply = feed(ACCOUNT);
                    reply["accounts"][0]["windows"][0]["resets_at"] = json!(next_second);
                    reply
                };
                std::thread::sleep(Duration::from_millis(deadline_ms.saturating_sub(now()) + 1));
                Some(reply)
            }),
            Self::OtherAccount => stand.quotas(feed("go:other")),
            // A recovery cannot enable a Go model omitted from the original listing check.
            Self::Down => stand.quotas(feed(ACCOUNT)),
            Self::Positive => return,
        }
        fs::write(root.join("free-only"), "").unwrap();
    }
}

fn local(case: Case) {
    pickup_through(
        "opencode",
        true,
        |_, stand| case.select(stand),
        |root, stand, record| case.before_entry(root, stand, record),
    );
}

#[test]
fn quota_boundary_local_down() {
    local(Case::Down);
}
#[test]
fn quota_boundary_local_lost() {
    local(Case::Lost);
}
