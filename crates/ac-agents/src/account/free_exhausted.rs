use super::Binding;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

const DAY_MS: u64 = 86_400_000;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    version: u64,
    agent: String,
    account_digest: String,
    observed_at: u64,
    provider_session: String,
    after_seq: u64,
    episode: String,
}

impl Binding {
    fn observation_dir(&self) -> PathBuf {
        self.home
            .join(".cache/agent-company/free-limit-observation")
    }

    fn account_digest(&self) -> String {
        Sha256::digest(self.account.as_bytes())[..16]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn observation_path(&self) -> PathBuf {
        let mut digest = Sha256::new();
        digest.update(self.agent.as_bytes());
        digest.update([0]);
        digest.update(self.account.as_bytes());
        let name: String = digest.finalize()[..16]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        self.observation_dir().join(format!("{name}.json"))
    }

    pub fn record_free_exhausted(
        &self,
        observed_at: u64,
        provider_session: &str,
        after_seq: u64,
        episode: &str,
    ) -> bool {
        if self.agent != "opencode" || self.account.is_empty() {
            return false;
        }
        let observation = Observation {
            version: 1,
            agent: self.agent.clone(),
            account_digest: self.account_digest(),
            observed_at,
            provider_session: provider_session.to_owned(),
            after_seq,
            episode: episode.to_owned(),
        };
        let Ok(bytes) = serde_json::to_vec(&observation) else {
            return false;
        };
        let dir = self.observation_dir();
        if fs::create_dir_all(&dir).is_err() {
            return false;
        }
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let staged = dir.join(format!(".{}.{}.tmp", std::process::id(), nanos));
        let Ok(mut file) = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&staged)
        else {
            return false;
        };
        if file.write_all(&bytes).is_err()
            || file.sync_all().is_err()
            || fs::rename(&staged, self.observation_path()).is_err()
        {
            let _ = fs::remove_file(&staged);
            return false;
        }
        true
    }

    pub fn free_exhausted_today(&self, now_ms: u64) -> bool {
        if self.agent != "opencode" || self.account.is_empty() {
            return false;
        }
        let Ok(bytes) = fs::read(self.observation_path()) else {
            return false;
        };
        let Ok(observation) = serde_json::from_slice::<Observation>(&bytes) else {
            return false;
        };
        observation.version == 1
            && observation.agent == self.agent
            && observation.account_digest == self.account_digest()
            && observation.observed_at <= now_ms.saturating_add(120_000)
            && observation.observed_at / DAY_MS == now_ms / DAY_MS
            && !observation.provider_session.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn binding(home: &std::path::Path, account: &str) -> Binding {
        serde_json::from_value(json!({
            "agent":"opencode","account":account,"home":home,"opencode_db":true
        }))
        .unwrap()
    }

    #[test]
    fn field_observation_is_bound_to_account_device_and_utc_day() {
        let dir = tempfile::tempdir().unwrap();
        let now = DAY_MS * 20_000 + 1_000;
        let first = binding(dir.path(), "go:first");
        let second = binding(dir.path(), "go:second");
        assert!(!first.free_exhausted_today(now));
        assert!(first.record_free_exhausted(now, "session-a", 0, "episode-a"));
        assert!(first.free_exhausted_today(now));
        assert!(!second.free_exhausted_today(now));
        assert!(!first.free_exhausted_today(now + DAY_MS));
        assert!(!first.free_exhausted_today(now - 120_001));
        assert!(first.record_free_exhausted(now, "session-a", 0, "episode-a"));
        fs::write(first.observation_path(), b"{broken").unwrap();
        assert!(!first.free_exhausted_today(now));
        assert!(second.record_free_exhausted(now, "session-b", 0, "episode-b"));
        assert!(second.free_exhausted_today(now));
    }
}
