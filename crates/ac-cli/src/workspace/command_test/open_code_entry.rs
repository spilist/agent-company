use super::*;
use std::time::Duration;

const ACCOUNT: &str = "go:1a40d318853e04e906f7";

use crate::fixture::now;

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
    let login = home.join(".local/share/opencode/opencode.db");
    let changing = login.clone();
    stand.quota_feed(move || {
        set_go_key(&changing, "another");
        Some(feed(ACCOUNT))
    });
    assert_login_refused(root, name);
    set_go_key(&login, "account-private");
}

pub(super) fn set_go_key(login: &Path, key: &str) {
    let db = rusqlite::Connection::open(login).unwrap();
    let value = json!({"type":"key","key":key}).to_string();
    let set = "UPDATE credential SET value=?1 WHERE integration_id='opencode-go' AND active=1";
    assert_eq!(db.execute(set, [value]).unwrap(), 1);
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Case {
    Down,
    Lost,
    Expire,
}

impl Case {
    pub(crate) fn select(self, stand: &Overlord) {
        match self {
            Self::Down => stand.quota_feed(|| None),
            // A reading with ten seconds left must still qualify for listing.
            Self::Expire => stand.quota_feed(|| Some(fresh_through(now() + 10_000))),
            Self::Lost => stand.quotas(feed(ACCOUNT)),
        }
    }

    pub(crate) fn before_entry(self, root: &Path, stand: &Overlord, record: &Value) {
        let listed = !matches!(self, Self::Down);
        assert_eq!(record["go_fallback"], listed, "{self:?}");
        match self {
            Self::Lost => stand.quota_feed(|| None),
            // The reply crosses the age limit. A clock read before the request admits Go.
            Self::Expire => stand.quota_feed(|| {
                let deadline_ms = now() + 1000;
                let reply = fresh_through(deadline_ms);
                std::thread::sleep(Duration::from_millis(deadline_ms.saturating_sub(now()) + 1));
                Some(reply)
            }),
            // A recovery cannot enable a Go model omitted from the original listing check.
            Self::Down => stand.quotas(feed(ACCOUNT)),
        }
        fs::write(root.join("free-only"), "").unwrap();
    }
}

#[test]
fn a_balance_lost_after_the_start_keeps_the_entry_free() {
    pickup_through(
        "opencode",
        |_, stand| Case::Lost.select(stand),
        |root, stand, record| Case::Lost.before_entry(root, stand, record),
    );
}
