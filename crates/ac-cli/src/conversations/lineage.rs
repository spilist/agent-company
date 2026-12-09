use super::{Result, generated, snapshot::Snapshot};
use ac_agents::Base;
use std::collections::{HashMap, HashSet};

struct Layout {
    parent: Option<Base>,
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
        let head = snapshots.first().ok_or("select a head log")?;
        let mut available = HashMap::new();
        for (index, snapshot) in snapshots.iter().enumerate() {
            if let Some(id) = &snapshot.lineage.rollout
                && available.insert(id, index).is_some()
            {
                return Err(format!("ambiguous sources for rollout {id}").into());
            }
        }
        let mut index = 0;
        let mut cutoff: Option<Base> = None;
        let mut seen = HashSet::new();
        let mut segments = Vec::new();
        loop {
            let snapshot = &snapshots[index];
            let id = snapshot
                .lineage
                .rollout
                .as_ref()
                .ok_or_else(|| format!("{} must retain its rollout filename", snapshot.path))?;
            if !seen.insert(id) {
                return Err("cycle in history base references".into());
            }
            if snapshot.session != head.session {
                return Err(
                    "selecting history inherited from another thread is not supported".into(),
                );
            }
            let layout = Layout::read(snapshot)?;
            let stop = cutoff
                .as_ref()
                .map_or(layout.end, |position| position.end_ordinal);
            if !generated::valid_range(layout.start, stop, layout.end) {
                return Err(
                    format!("{} has an out-of-range history boundary", snapshot.path).into(),
                );
            }
            let records = usize::try_from(stop - layout.start)?;
            if let Some(position) = &cutoff
                && u64::try_from(snapshot.records[records - 1].end)? != position.end_byte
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
            index = *available.get(&parent.rollout).ok_or_else(|| {
                format!(
                    "missing ancestor rollout {}; supply its original log",
                    parent.rollout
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
        let parent = snapshot.lineage.base.clone()?;
        let start = parent.as_ref().map_or(0, |position| position.end_ordinal);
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

#[cfg(test)]
mod tests;
