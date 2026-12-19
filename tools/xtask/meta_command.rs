pub(crate) enum MetaCommand {
    Plan,
    Test,
    Aggregate,
    Record,
    SeedRequest,
}

impl MetaCommand {
    pub(crate) fn parse(target: &str) -> Option<Self> {
        Some(match target {
            "ci-plan" => Self::Plan,
            "ci-test" => Self::Test,
            "ci-aggregate" => Self::Aggregate,
            "ci-record" => Self::Record,
            "ci-seed-request" => Self::SeedRequest,
            _ => return None,
        })
    }
}
