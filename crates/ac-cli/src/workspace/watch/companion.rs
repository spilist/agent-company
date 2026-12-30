#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Check {
    pub(super) subject: String,
    pub(super) command: Vec<String>,
    #[serde(default)]
    pub(super) owner: Option<String>,
    #[serde(default)]
    pub(super) notify_main_if_unowned: bool,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Checks {
    pub(super) every_seconds: u64,
    pub(super) valid_seconds: u64,
    #[serde(default)]
    pub(super) unknown_seconds: Option<u64>,
    #[serde(default)]
    pub(super) settle_seconds: Option<u64>,
    pub(super) checks: Vec<Check>,
}

pub(super) const WARNING: &str = "External contributions monitor unknown";

pub(super) fn include(checks: &mut Checks, executable: &str) -> Option<&'static str> {
    if !checks
        .checks
        .iter()
        .any(|check| check.subject == "Integration PR lifecycle")
    {
        return None;
    }
    if let Some(existing) = checks
        .checks
        .iter()
        .find(|check| check.subject == "External contributions")
    {
        let program = existing.command.first().map(String::as_str);
        let same = program == Some(executable)
            || program.is_some_and(|program| {
                std::fs::canonicalize(program)
                    .ok()
                    .zip(std::fs::canonicalize(executable).ok())
                    .is_some_and(|(a, b)| a == b)
            });
        let intended = same
            && existing
                .command
                .get(1..)
                .is_some_and(|tail| tail == ["worker", "external-pulls", "--check"])
            && existing.owner.is_none()
            && existing.notify_main_if_unowned;
        return (!intended).then_some("the configured subject names a different check");
    }
    let count = checks.checks.len() + 1;
    let round = checks.every_seconds + 10 * count as u64;
    if count > 50 || checks.valid_seconds < 2 * round {
        return Some(
            "a free subject and enough validity for another ten-second check are required",
        );
    }
    checks.checks.push(Check {
        subject: "External contributions".into(),
        command: [executable, "worker", "external-pulls", "--check"]
            .map(String::from)
            .into(),
        owner: None,
        notify_main_if_unowned: true,
    });
    None
}
