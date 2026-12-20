use super::rotation::Entry;

pub(super) fn flags(entries: &[Entry], agent: &str, account: Option<&str>) -> (bool, bool) {
    let listed = account.is_some_and(|account| {
        entries
            .iter()
            .any(|e| e.agent == agent && e.enabled && e.account == account)
    });
    let off = !entries.iter().any(|e| e.agent == agent && e.enabled);
    (listed, off)
}

pub(super) fn state(
    config: &Option<Option<Vec<Entry>>>,
    agent: &str,
    account: Option<&str>,
) -> (bool, Option<bool>) {
    match config {
        Some(Some(entries)) => {
            let (listed, off) = flags(entries, agent, account);
            (listed, Some(off))
        }
        _ => (false, None),
    }
}
