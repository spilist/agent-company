use super::{Result, State, count, generated, load, lock, root};

pub(super) fn occupancy(state: &State, count: usize) -> Vec<bool> {
    (0..count)
        .map(|i| state.slots.get(i).is_some_and(|slot| slot.holder.is_some()))
        .collect()
}

pub(crate) fn snapshot() -> Result<(usize, Vec<String>)> {
    let root = root()?;
    let _lock = lock(&root)?;
    let state = load(&root)?;
    let mask = occupancy(&state, count()?);
    let owners = state
        .slots
        .iter()
        .filter_map(|s| s.holder.as_ref().map(|h| h.owner.clone()))
        .collect::<Vec<_>>();
    let free = (generated::vacancies(&mask) as usize).min(mask.len().saturating_sub(owners.len()));
    Ok((free, owners))
}
pub(crate) fn availability() -> Result<(usize, usize)> {
    let root = root()?;
    let _lock = lock(&root)?;
    let mask = occupancy(&load(&root)?, count()?);
    Ok((generated::vacancies(&mask) as usize, mask.len()))
}
