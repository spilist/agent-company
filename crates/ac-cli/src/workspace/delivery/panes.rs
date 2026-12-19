use super::{generated, overlord};
use crate::{storage, workspace::Result};
use std::{collections::BTreeMap, path::Path, sync::Mutex, time::Instant};

pub type Panes = Vec<(String, String, bool)>;

#[derive(Default)]
pub struct Watch {
    asked: Mutex<Option<Instant>>,
    seen: Mutex<Panes>,
}

impl Watch {
    pub fn panes(&self) -> Panes {
        *self.asked.lock().unwrap() = Some(Instant::now());
        self.seen.lock().unwrap().clone()
    }
    pub fn observe(&self, base: &str) {
        self.observe_at(Instant::now(), || {
            overlord::sessions(base)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|pane| Some((pane.session_id?, pane.pane, pane.state_approx)))
                .collect()
        });
    }
    /// One watch pass at `now`: the panes are read only while someone asked within the
    /// watched window. A test supplies the clock and the read; the daemon passes the real ones.
    fn observe_at(&self, now: Instant, read: impl FnOnce() -> Panes) {
        let asked = *self.asked.lock().unwrap();
        let panes = if asked.is_some_and(|at| {
            generated::watched(now.saturating_duration_since(at).as_secs())
        }) {
            read()
        } else {
            vec![]
        };
        *self.seen.lock().unwrap() = panes;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn panes_are_read_only_while_someone_has_asked_within_the_window() {
        let watch = Watch::default();
        let pane = || vec![("session".to_owned(), "%1".to_owned(), false)];
        let asked = Instant::now();
        *watch.asked.lock().unwrap() = Some(asked);
        let at = |seconds| asked + Duration::from_secs(seconds);
        watch.observe_at(at(9), pane);
        assert_eq!(watch.panes(), pane(), "asked 9 seconds ago is watched");
        *watch.asked.lock().unwrap() = Some(asked);
        watch.observe_at(at(10), || panic!("the window has lapsed"));
        *watch.asked.lock().unwrap() = Some(asked);
        assert!(watch.seen.lock().unwrap().is_empty());
        // Asking again opens the window for the next pass.
        let again = at(30);
        *watch.asked.lock().unwrap() = Some(again);
        watch.observe_at(again, pane);
        assert_eq!(watch.seen.lock().unwrap().clone(), pane());
    }
}

fn shown<'a>(panes: &'a Panes, provider: &str) -> Option<&'a str> {
    let matching: Vec<_> = panes
        .iter()
        .filter(|(session, ..)| generated::runs(provider, session))
        .collect();
    let facts: Vec<generated::Pane> = matching
        .iter()
        .map(|(_, _, approximate)| generated::Pane {
            idle: false,
            approximate: *approximate,
            asked: false,
        })
        .collect();
    generated::receiver_certain(generated::receiver(true, true, false, &facts))
        .then(|| matching[0].1.as_str())
}

pub fn chosen(root: &Path, panes: &Panes) -> Result<BTreeMap<String, String>> {
    if panes.is_empty() {
        return Ok(BTreeMap::new());
    }
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let routes = db
        .prepare("SELECT t.id,json_extract(s.document,'$.provider_session') FROM workspace_threads t JOIN workspace_sessions s ON s.id=t.session")?
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(routes
        .into_iter()
        .filter_map(|(thread, provider)| Some((thread, shown(panes, &provider)?.to_owned())))
        .collect())
}

pub(in crate::workspace) fn facts(panes: &[&overlord::Pane]) -> Vec<generated::Pane> {
    panes
        .iter()
        .map(|p| generated::Pane {
            idle: generated::is_idle(&p.state),
            approximate: p.state_approx,
            asked: p.pending_questions > 0,
        })
        .collect()
}
