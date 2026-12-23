use super::{Result, rotation, seat_settings::Settings};

#[derive(Debug, PartialEq)]
pub(super) enum Stop {
    Off,
    Unreadable(String),
    Skipped,
    Overloaded,
}

impl Stop {
    pub(super) fn says(&self) -> &str {
        match self {
            Self::Off => "The start switch is off in Settings",
            Self::Unreadable(error) => error,
            Self::Skipped => "Every worker CLI is skipped on this machine in Settings",
            Self::Overloaded => "overloaded",
        }
    }
}

pub(super) struct Admission {
    pub(super) skipped: Vec<String>,
    pub(super) stop: Option<Stop>,
    local: Option<Vec<rotation::Entry>>,
}

impl Admission {
    pub(super) fn admits(&self, cli: &str) -> bool {
        let local = self.local.as_ref();
        self.stop.is_none()
            && !self.skipped.iter().any(|name| name == cli)
            && local.is_none_or(|entries| rotation::enabled_here(entries, cli))
    }
}

pub(super) fn here(settings: Result<Settings>) -> Admission {
    judge(
        settings,
        || super::seat_settings::here(&super::base()?),
        super::machines::overloaded_now(),
    )
}

/// Also what this machine's worker-agents.json enables, as window rotation reads it.
pub(super) fn wake(settings: Result<Settings>) -> Admission {
    let mut admission = here(settings);
    if admission.stop.is_none() {
        match super::seat::agents_path().and_then(|path| rotation::configured(&path)) {
            Ok(local) => admission.local = local,
            Err(error) => admission.stop = Some(Stop::Unreadable(error.to_string())),
        }
    }
    admission
}

pub(super) fn selection(settings: Result<Settings>, automatic: bool) -> Result<Vec<String>> {
    let admission = here(settings.map(|mut settings| {
        settings.enabled |= !automatic;
        settings
    }));
    match admission.stop {
        Some(Stop::Overloaded) if !automatic => Ok(admission.skipped),
        Some(stop) => Err(stop.says().into()),
        None => Ok(admission.skipped),
    }
}

fn judge(
    settings: Result<Settings>,
    host: impl FnOnce() -> Result<String>,
    overloaded: bool,
) -> Admission {
    let skipped = settings.and_then(|settings| {
        let skipped = settings.enabled.then(|| settings.skipped_here(host));
        skipped.transpose()
    });
    let (skipped, stop) = match skipped {
        Err(error) => (Vec::new(), Some(Stop::Unreadable(error.to_string()))),
        Ok(None) => (Vec::new(), Some(Stop::Off)),
        Ok(Some(skipped)) => {
            let every = ac_agents::worker::WORKERS;
            let none = every
                .iter()
                .all(|cli| skipped.iter().any(|s| s == cli.name));
            let stop = none.then_some(Stop::Skipped);
            (skipped, stop.or(overloaded.then_some(Stop::Overloaded)))
        }
    };
    Admission {
        skipped,
        stop,
        local: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_readable_open_switch_on_an_unloaded_machine_admits_an_unskipped_cli() {
        let on = |skip: &[&str]| Ok(Settings::skipping(skip));
        let named = || Ok("host-a".to_owned());
        let open = judge(on(&["claude@host-a", "codex@host-b"]), named, false);
        assert_eq!((open.admits("claude"), open.admits("codex")), (false, true));
        let unnamed = judge(on(&["claude@host-a"]), || Err("down".into()), false);
        assert!(matches!(unnamed.stop, Some(Stop::Unreadable(_))));
        for (admission, stop) in [
            (judge(Ok(Settings::default()), named, false), Stop::Off),
            (judge(on(&[]), named, true), Stop::Overloaded),
            (
                judge(Err("locked".into()), named, false),
                Stop::Unreadable("locked".into()),
            ),
        ] {
            assert!(!admission.admits("codex"));
            assert_eq!(admission.stop, Some(stop));
        }
    }
}
