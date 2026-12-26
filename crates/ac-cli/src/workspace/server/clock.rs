use super::{App, Arc, Result};
use serde_json::{Value, json};
use std::{
    path::Path,
    time::{Duration, SystemTime},
};

pub(super) fn named(name: &'static str, run: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            super::super::client::patrol();
            run()
        })
        .expect("a patrol thread starts");
}

pub(super) fn every(
    name: &'static str,
    seconds: u64,
    app: Arc<App>,
    work: &'static str,
    pass: impl FnMut(&Path) -> Result<Option<Duration>> + Send + 'static,
) {
    let sleep = move || std::thread::sleep(Duration::from_secs(seconds));
    paced(name, app, work, |_| String::new(), sleep, pass);
}

pub(super) fn every_beside(
    name: &'static str,
    seconds: u64,
    app: Arc<App>,
    work: &'static str,
    pass: impl FnMut(&Path) -> Result<Option<Duration>> + Send + 'static,
) {
    let sleep = move || crate::slots::wait_moved(Duration::from_secs(seconds));
    let beside = super::super::worker::holdings::beside_store;
    paced(name, app, work, beside, sleep, pass);
}

fn landing_pace(named: Option<&str>) -> Duration {
    let millis = named.and_then(|value| value.parse().ok());
    Duration::from_millis(millis.filter(|n| (100..=2000).contains(n)).unwrap_or(2000))
}

fn paced(
    name: &'static str,
    app: Arc<App>,
    work: &'static str,
    beside: impl Fn(&Path) -> String + Send + 'static,
    sleep: impl Fn() + Send + 'static,
    mut pass: impl FnMut(&Path) -> Result<Option<Duration>> + Send + 'static,
) {
    named(name, move || {
        let mut rest: Option<(_, SystemTime, Option<SystemTime>)> = None;
        let mut last_error = None;
        loop {
            let revision = app.revision();
            let (now, state) = (SystemTime::now(), (revision, beside(&app.root)));
            if revision.is_none()
                || rest.as_ref().is_none_or(|(seen, since, until)| {
                    *seen != state || now < *since || until.is_some_and(|until| now >= until)
                })
            {
                rest = match pass(&app.root) {
                    Ok(wait) => {
                        last_error = None;
                        wait.map(|wait| (state, now, now.checked_add(wait)))
                    }
                    Err(error) => {
                        let message = error.to_string();
                        if last_error.as_ref() != Some(&message) {
                            eprintln!("Agent Company could not {work}: {message}");
                            last_error = Some(message);
                        }
                        None
                    }
                };
            }
            sleep();
        }
    });
}

pub(super) fn landing(app: &Arc<App>) {
    let mut last_hold = None;
    let named = std::env::var("AC_LANDING_PASS_MILLIS").ok();
    let pace = landing_pace(named.as_deref());
    paced(
        "landing",
        app.clone(),
        "integrate reported work",
        |_| String::new(),
        move || std::thread::sleep(pace),
        move |store| {
            // At most one immediate follow-up, with a fresh lock, actor and selection.
            let mut pass = || super::super::landing::supervisor::configured(store, &mut last_hold);
            match pass()? {
                Some(Duration::ZERO) => pass(),
                wait => Ok(wait),
            }
        },
    );
}

pub(super) fn delivery(app: &Arc<App>, overlord: Option<String>, endpoint: String) {
    let backlog = Arc::new(super::super::delivery::Backlog::default());
    for (primary, name, work) in [
        (true, "deliver-main", "deliver main input"),
        (false, "deliver-worker", "deliver worker input"),
    ] {
        let base = overlord.clone();
        let local = endpoint.clone();
        let backlog = backlog.clone();
        every(name, 2, app.clone(), work, move |store| {
            super::super::delivery::tick(store, base.as_deref(), &local, primary, &backlog)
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

#[test]
fn only_a_named_pace_shortens_the_two_second_landing_pass() {
    for unchanged in [None, Some(""), Some("99"), Some("2001"), Some("fast")] {
        assert_eq!(landing_pace(unchanged), Duration::from_secs(2));
    }
    assert_eq!(landing_pace(Some("250")), Duration::from_millis(250));
}

#[cfg(test)]
#[path = "clock_tests.rs"]
mod tests;
