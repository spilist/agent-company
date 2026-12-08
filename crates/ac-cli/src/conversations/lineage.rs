use super::{Result, codex::Snapshot, generated};
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

#[derive(Deserialize)]
struct HistoryPosition {
    thread_id: String,
    end_ordinal_exclusive: u64,
    end_byte_offset: u64,
}

struct Layout {
    parent: Option<HistoryPosition>,
    start: u64,
    end: u64,
}

pub struct Selection {
    pub session: String,
    pub head: String,
    pub occurrences: Vec<(String, usize)>,
}

impl Selection {
    pub fn resolve(snapshots: &[Snapshot]) -> Result<Self> {
        let head = snapshots.first().ok_or("select a Codex head log")?;
        let mut available = HashMap::new();
        for (index, snapshot) in snapshots.iter().enumerate() {
            if let Some(id) = rollout_id(snapshot)
                && available.insert(id.clone(), index).is_some()
            {
                return Err(format!("ambiguous sources for rollout {id}").into());
            }
        }
        let mut index = 0;
        let mut cutoff: Option<HistoryPosition> = None;
        let mut seen = HashSet::new();
        let mut segments = Vec::new();
        loop {
            let snapshot = &snapshots[index];
            let id = rollout_id(snapshot).ok_or_else(|| {
                format!("{} must retain its Codex rollout filename", snapshot.path)
            })?;
            if !seen.insert(id) {
                return Err("cycle in Codex history_base references".into());
            }
            if snapshot.session != head.session {
                return Err(
                    "selecting history inherited from another thread is not supported".into(),
                );
            }
            let layout = Layout::read(snapshot)?;
            let stop = cutoff
                .as_ref()
                .map_or(layout.end, |position| position.end_ordinal_exclusive);
            if !generated::valid_range(layout.start, stop, layout.end) {
                return Err(
                    format!("{} has an out-of-range history boundary", snapshot.path).into(),
                );
            }
            let records = usize::try_from(stop - layout.start)?;
            if let Some(position) = &cutoff
                && u64::try_from(snapshot.records[records - 1].end)? != position.end_byte_offset
            {
                return Err(format!(
                    "{} has inconsistent ordinal and byte boundaries",
                    snapshot.path
                )
                .into());
            }
            if snapshot.records[..records]
                .iter()
                .any(|record| record.rollback)
            {
                return Err("legacy rollback markers require a separate history adapter".into());
            }
            let events = snapshot
                .events
                .iter()
                .filter_map(|(line, _)| {
                    let ordinal = snapshot.records[*line - 1].ordinal?;
                    generated::before_cut(ordinal, stop).then(|| (snapshot.digest.clone(), *line))
                })
                .collect::<Vec<_>>();
            segments.push(events);
            let Some(parent) = layout.parent else { break };
            index = *available.get(&parent.thread_id).ok_or_else(|| {
                format!(
                    "missing ancestor rollout {}; supply its original log",
                    parent.thread_id
                )
            })?;
            cutoff = Some(parent);
        }
        Ok(Self {
            session: head.session.clone(),
            head: head.digest.clone(),
            occurrences: segments.into_iter().rev().flatten().collect(),
        })
    }
}

impl Layout {
    fn read(snapshot: &Snapshot) -> Result<Self> {
        let metadata = snapshot
            .metadata
            .as_ref()
            .ok_or("a selected log must start with session_meta")?;
        if metadata["history_mode"] != "paginated" {
            return Err("conversation selection requires paginated Codex logs".into());
        }
        let parent: Option<HistoryPosition> = match metadata.get("history_base") {
            None | Some(serde_json::Value::Null) => None,
            Some(value) => Some(serde_json::from_value(value.clone())?),
        };
        let start = parent
            .as_ref()
            .map_or(0, |position| position.end_ordinal_exclusive);
        let end = start
            .checked_add(u64::try_from(snapshot.records.len())?)
            .ok_or("rollout ordinal overflow")?;
        for (index, record) in snapshot.records.iter().enumerate() {
            if record.ordinal != Some(start + u64::try_from(index)?) {
                return Err(format!(
                    "{}:{}: missing or discontinuous rollout ordinal",
                    snapshot.path,
                    index + 1
                )
                .into());
            }
        }
        Ok(Self { parent, start, end })
    }
}

fn rollout_id(snapshot: &Snapshot) -> Option<String> {
    let name = Path::new(&snapshot.path).file_name()?.to_str()?;
    let core = name.strip_prefix("rollout-")?.strip_suffix(".jsonl")?;
    let ids = core.get(19..)?.strip_prefix('-')?;
    let (owner, rollout) = ids.split_once('_').unwrap_or((ids, ids));
    (owner == snapshot.session && !rollout.is_empty()).then(|| rollout.to_owned())
}

#[cfg(test)]
mod tests;
