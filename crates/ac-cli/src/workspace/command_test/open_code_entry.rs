use super::*;
use std::time::{Duration, UNIX_EPOCH};

const ACCOUNT: &str = "go:1a40d318853e04e906f7";

fn now() -> u64 {
    UNIX_EPOCH.elapsed().unwrap().as_millis() as u64
}

fn feed(id: &str) -> Value {
    json!({"accounts":[{"id":id,"provider":"go","updated_at":now(),"windows":go_windows()}]})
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
        if matches!(self, Self::Down) {
            stand.quota_feed(|| None);
        } else {
            let mut snapshot = feed(ACCOUNT);
            if matches!(self, Self::Expire) {
                let deadline = now() + 10_000;
                snapshot["accounts"][0]["updated_at"] = json!(deadline - 1_200_000);
            }
            stand.quotas(snapshot);
        }
    }

    pub(crate) fn before_entry(self, root: &Path, stand: &Overlord, record: &Value) {
        assert_eq!(
            record["go_fallback"],
            !matches!(self, Self::Down),
            "{self:?}"
        );
        match self {
            Self::Lost => stand.quota_feed(|| None),
            Self::Expire => std::thread::sleep(Duration::from_secs(10)),
            // The response starts positive. Sampling time before the request would admit Go.
            Self::Reset => stand.quota_feed(|| {
                let mut reply = feed(ACCOUNT);
                let reset = now() / 1000 + 1;
                reply["accounts"][0]["windows"][0]["resets_at"] = json!(reset);
                std::thread::sleep(Duration::from_millis(
                    (reset * 1000).saturating_sub(now()) + 1,
                ));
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
#[test]
fn quota_boundary_local_reset() {
    local(Case::Reset);
}
#[test]
fn quota_boundary_local_other_account() {
    local(Case::OtherAccount);
}
#[test]
fn quota_boundary_local_age() {
    local(Case::Expire);
}
