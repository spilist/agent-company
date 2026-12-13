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
        let asked = *self.asked.lock().unwrap();
        let panes = if asked.is_some_and(|at| generated::watched(at.elapsed().as_secs())) {
            overlord::sessions(base)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|pane| Some((pane.session_id?, pane.pane, pane.state_approx)))
                .collect()
        } else {
            vec![]
        };
        *self.seen.lock().unwrap() = panes;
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
