// Generated from journal/spec/SourceOrigin.lean.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Unknown,
    Human,
    Internal,
    Conflict,
}

pub fn classify(human: bool, internal: bool) -> Origin {
    match (human, internal) {
        (false, false) => Origin::Unknown,
        (false, true) => Origin::Internal,
        (true, false) => Origin::Human,
        (true, true) => Origin::Conflict,
    }
}

pub fn permits_human_source(human: bool, internal: bool) -> bool {
    match (human, internal) {
        (false, false) => false,
        (false, true) => false,
        (true, false) => true,
        (true, true) => false,
    }
}
