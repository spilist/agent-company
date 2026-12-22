use super::*;

pub(crate) fn start(root: &Path, base: Option<&str>) {
    let Some(base) = base.filter(|s| !s.is_empty()).map(str::to_owned) else {
        return;
    };
    let root = root.to_owned();
    std::thread::spawn(move || {
        let mut last = None;
        loop {
            let due = last.as_ref().is_none_or(|(_, at): &(Local, Instant)| {
                rules::refresh_due(at.elapsed().as_secs())
            });
            let fresh = due.then(|| survey_credits(&base).ok()).flatten();
            let mut after = 300;
            if let Some(next) = step(&mut last, fresh, |host| facts::observe(host, now())) {
                after = next;
                if let Some(((survey, _), _)) = &mut last
                    && let Some(members) = crate::workspace::worker::progress::members(&base, now())
                {
                    survey.members = members;
                }
                if let Some((reading, _)) = &last
                    && let Ok(mut tmp) = tempfile::NamedTempFile::new_in(&root)
                    && serde_json::to_writer(&mut tmp, reading).is_ok()
                {
                    let _ = tmp.persist(root.join(LOCAL));
                }
            }
            std::thread::sleep(Duration::from_secs(after));
        }
    });
}

pub(super) type Local = (Survey, Vec<String>);

/// One pass of the controller's own reading. The survey asks Overlord and every CLI, so it keeps
/// its own cadence: a FRESH one replaces everything. Otherwise only the host's own facts are read
/// again by OBSERVE, keeping the survey's time and CLI readings. Returns the seconds until the
/// next pass when there is a reading to store, and nothing before the first survey succeeded.
pub(super) fn step(
    last: &mut Option<(Local, Instant)>,
    fresh: Option<Local>,
    observe: impl FnOnce(&str) -> facts::Facts,
) -> Option<u64> {
    match (fresh, &mut *last) {
        (Some(fresh), _) => *last = Some((fresh, Instant::now())),
        (None, Some(((s, _), _))) => s.machine = Some(observe(&s.host)),
        (None, None) => return None,
    }
    let ((survey, _), _) = last.as_ref()?;
    let mobility = survey
        .machine
        .as_ref()
        .map_or(Mobility::Unknown, |m| m.mobility);
    Some(rules::observe_after(mobility))
}
