use super::{share::Share, views::Views};
use crate::{
    storage,
    workspace::{
        Result,
        delivery::{self, Checks, Mark},
        landing, lifecycle,
        push::direct::Direct,
        worker::machines::retire,
    },
};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock, atomic::AtomicU64},
    time::SystemTime,
};

pub(super) struct App {
    pub(super) root: PathBuf,
    pub(super) monitor: Mutex<Connection>,
    pub(super) empty: Mutex<Option<(i64, String, String, bool)>>,
    pub(super) origin: String,
    pub(super) commander_login: Option<String>,
    pub(super) proxy_uid: u32,
    pub(super) address: SocketAddr,
    pub(super) overlord: Option<(String, String)>,
    pub(super) host: OnceLock<String>,
    pub(super) started: SystemTime,
    pub(super) push_lock: Arc<Mutex<()>>,
    pub(super) push_generation: AtomicU64,
    pub(super) direct: Mutex<Option<Arc<Direct>>>,
    pub(super) share: Share,
    pub(super) views: Views,
}

pub(super) const CHECKS: Checks = Checks {
    notices: landing::notice::notices(),
    retired: retire::silent,
};

pub(super) fn monitor(root: &Path) -> Result<Mutex<Connection>> {
    let monitor = storage::database(&root.join("journal.sqlite3"))?;
    let mode: String = monitor.query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0))?;
    if mode != "wal" {
        return Err("Workspace requires SQLite write-ahead logging on a local filesystem".into());
    }
    monitor.execute_batch("PRAGMA query_only=ON")?;
    Ok(Mutex::new(monitor))
}

pub(super) fn endpoint(address: SocketAddr) -> String {
    format!("http://{address}/agent-company")
}

impl App {
    pub(super) fn overlord(&self) -> Option<&str> {
        self.overlord.as_ref().map(|(base, _)| base.as_str())
    }

    pub(super) fn mark(&self, scope: Mark) -> Result<()> {
        let (root, endpoint) = (&self.root, endpoint(self.address));
        let db = storage::read_database(&root.join("journal.sqlite3"))?;
        let (_, marked, _) = delivery::mark(&db, root, &endpoint, scope, &CHECKS.notices)?;
        if lifecycle::main_session(&db)?.is_some() && !marked {
            return Err("The main session's hook marker could not be written".into());
        }
        Ok(())
    }

    // data_version is comparable only on the same connection. Never write
    // through this handle or keep a transaction open across observations.
    pub(super) fn revision(&self) -> Option<i64> {
        #[cfg(test)]
        test_hooks::observe(&self.root, "revision");
        self.monitor
            .lock()
            .ok()?
            .query_row("PRAGMA data_version", [], |r| r.get(0))
            .ok()
    }
    pub(super) fn replies(
        &self,
        actor: String,
        provider: String,
        peer_replies: bool,
    ) -> Result<Value> {
        // Sample before the read. A concurrent commit can cause a miss,
        // never stamp a previous empty list with a newer version.
        let key = self
            .revision()
            .map(|v| (v, actor.clone(), provider.clone(), peer_replies));
        if let Some(k) = &key
            && self
                .empty
                .lock()
                .is_ok_and(|saved| saved.as_ref() == Some(k))
        {
            return Ok(json!({"owed":[]}));
        }
        let answer = delivery::replies(&self.root, &actor, &provider, peer_replies)?;
        if answer["owed"].as_array().is_some_and(Vec::is_empty)
            && let Ok(mut saved) = self.empty.lock()
        {
            *saved = key;
        }
        Ok(answer)
    }
}

#[cfg(test)]
pub(super) mod test_hooks {
    use std::{
        collections::HashMap,
        path::{Path, PathBuf},
        sync::{Arc, Mutex, OnceLock},
    };

    type Hook = Arc<dyn Fn(&'static str) + Send + Sync>;

    fn hooks() -> &'static Mutex<HashMap<PathBuf, Hook>> {
        static HOOKS: OnceLock<Mutex<HashMap<PathBuf, Hook>>> = OnceLock::new();
        HOOKS.get_or_init(Default::default)
    }

    pub(in crate::workspace::server) struct Guard(PathBuf);

    impl Drop for Guard {
        fn drop(&mut self) {
            hooks()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&self.0);
        }
    }

    pub(in crate::workspace::server) fn install(
        root: &Path,
        hook: impl Fn(&'static str) + Send + Sync + 'static,
    ) -> Guard {
        let key = root.to_path_buf();
        hooks()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key.clone(), Arc::new(hook));
        Guard(key)
    }

    pub(in crate::workspace::server) fn observe(root: &Path, point: &'static str) {
        let hook = hooks()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(root)
            .cloned();
        if let Some(hook) = hook {
            hook(point);
        }
    }
}
