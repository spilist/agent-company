use super::{App, Arc, Result};
use serde_json::{Value, json};
use std::{
    path::Path,
    time::{Duration, SystemTime},
};

pub(super) fn every(
    seconds: u64,
    app: Arc<App>,
    work: &'static str,
    pass: impl FnMut(&Path) -> Result<Option<Duration>> + Send + 'static,
) {
    let root = app.root.clone();
    let looped = Looped {
        seconds,
        report_after: super::health::REPORT_AFTER,
        board: &super::health::BOARD,
        work,
    };
    looped.spawn(root, move || app.revision(), pass);
}

/// One service loop: run `pass` when the journal moved or its wait is over, log a new error once,
/// and show the loop on the board after `report_after` of failure, until its first success.
pub(super) struct Looped {
    pub seconds: u64,
    pub report_after: Duration,
    pub board: &'static super::health::Board,
    pub work: &'static str,
}

impl Looped {
    pub(super) fn spawn(
        self,
        root: std::path::PathBuf,
        revision: impl Fn() -> Option<i64> + Send + 'static,
        mut pass: impl FnMut(&Path) -> Result<Option<Duration>> + Send + 'static,
    ) {
        std::thread::spawn(move || {
            let work = self.work;
            let mut rest: Option<(_, SystemTime, Option<SystemTime>)> = None;
            let mut last_error = None;
            let mut failing = super::health::Failing::new(work, self.report_after);
            loop {
                let (revision, now) = (revision(), SystemTime::now());
                if revision.is_none()
                    || rest.is_none_or(|(seen, since, until)| {
                        seen != revision || now < since || until.is_some_and(|until| now >= until)
                    })
                {
                    rest = match pass(&root) {
                        Ok(wait) => {
                            last_error = None;
                            failing.recovered(self.board, &root);
                            wait.map(|wait| (revision, now, now.checked_add(wait)))
                        }
                        Err(error) => {
                            let message = error.to_string();
                            if last_error.as_ref() != Some(&message) {
                                eprintln!("Agent Company could not {work}: {message}");
                                last_error = Some(message.clone());
                            }
                            failing.failed(self.board, &root, &message, std::time::Instant::now());
                            None
                        }
                    };
                }
                std::thread::sleep(Duration::from_secs(self.seconds));
            }
        });
    }
}

pub(super) fn landing(app: &Arc<App>) {
    let mut last_hold = None;
    every(2, app.clone(), "integrate reported work", move |store| {
        // At most one immediate follow-up, with a fresh lock, actor and selection.
        let mut pass = || super::super::landing::supervisor::configured(store, &mut last_hold);
        match pass()? {
            Some(Duration::ZERO) => pass(),
            wait => Ok(wait),
        }
    });
}

pub(super) fn delivery(app: &Arc<App>, overlord: Option<String>, endpoint: String) {
    for (primary, work) in [
        (true, "deliver main input"),
        (false, "deliver worker input"),
    ] {
        let base = overlord.clone();
        let local = endpoint.clone();
        every(2, app.clone(), work, move |store| {
            super::super::delivery::tick(store, base.as_deref(), &local, primary)
        });
    }
}

pub(super) fn monitor(root: &Path) -> Result<std::sync::Mutex<rusqlite::Connection>> {
    let monitor = crate::storage::database(&root.join("journal.sqlite3"))?;
    let mode: String = monitor.query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0))?;
    if mode != "wal" {
        return Err("Workspace requires SQLite write-ahead logging on a local filesystem".into());
    }
    monitor.execute_batch("PRAGMA query_only=ON")?;
    Ok(std::sync::Mutex::new(monitor))
}
impl App {
    // data_version is comparable only on the same connection. Never write
    // through this handle or keep a transaction open across observations.
    pub(super) fn revision(&self) -> Option<i64> {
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
        let answer = super::super::delivery::replies(&self.root, &actor, &provider, peer_replies)?;
        if answer["owed"].as_array().is_some_and(Vec::is_empty)
            && let Ok(mut saved) = self.empty.lock()
        {
            *saved = key;
        }
        Ok(answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn row(root: &Path) -> Option<String> {
        super::super::health::conditions(root)
            .into_iter()
            .find(|c| c.subject == "service loop: resume waiting workers")
            .map(|c| c.summary)
    }

    fn until(what: &str, mut ready: impl FnMut() -> bool) {
        for _ in 0..80 {
            if ready() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("{what}");
    }

    #[test]
    fn a_service_loop_that_fails_is_shown_on_the_board_and_leaves_it_at_its_first_success() {
        let root = tempfile::tempdir().unwrap();
        let board: &'static super::super::health::Board =
            Box::leak(Box::new(super::super::health::Board::new()));
        let failing = std::sync::Arc::new(AtomicBool::new(true));
        let flag = failing.clone();
        Looped {
            seconds: 1,
            report_after: Duration::from_secs(1),
            board,
            work: "resume waiting workers",
        }
        .spawn(
            root.path().to_owned(),
            || None,
            move |_| {
                if flag.load(Ordering::SeqCst) {
                    Err("Workspace response exceeds the 64 MiB limit for this read".into())
                } else {
                    Ok(None)
                }
            },
        );
        assert_eq!(row(root.path()), None);
        until("the failing loop to be shown", || {
            row(root.path()).is_some()
        });
        assert!(row(root.path()).unwrap().contains("64 MiB limit"));
        failing.store(false, Ordering::SeqCst);
        until("the recovered loop to leave the board", || {
            row(root.path()).is_none()
        });
    }
}
