// Generated from journal/spec/MachineFiles.lean.
pub const RULES: &str = "File reads require authenticated access, an exposed entry, an allowed path, a handle confined to its original anchor, and a supported entry type.\n\n| Request at a stable observation | Permitted | Returns bytes |\n|---|---|---|\n| Request::Metadata | true | false |\n| Request::Content(ExpectedVersion::Absent) | false | false |\n| Request::Content(ExpectedVersion::Invalid) | false | false |\n| Request::Content(ExpectedVersion::Different) | false | false |\n| Request::Content(ExpectedVersion::Matching) | true | true |\n\n| Existing viewer state | Operation | Result |\n|---|---|---|\n| Absent | Activate | Reject |\n| Absent | Renew | Reject |\n| Absent | Close | Absent |\n| Reserved | Activate | Active |\n| Reserved | Renew | Reject |\n| Reserved | Close | Absent |\n| Active | Activate | Active |\n| Active | Renew | Active |\n| Active | Close | Absent |\n";

/// Native credential and original-root descriptor adapters establish these facts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Access {
    pub authenticated: bool,
    pub exposed_root: bool,
    pub allowed_path: bool,
    pub confined_handle: bool,
    pub supported_entry: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Observation {
    Unavailable,
    Missing,
    Changed,
    Observed,
}

/// Token states describe metadata observations, not immutable-content proofs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExpectedVersion {
    Absent,
    Invalid,
    Different,
    Matching,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Request {
    Metadata,
    Content(ExpectedVersion),
}

/// Absent includes closed, expired and old-epoch identities; only reserve mints a fresh ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewState {
    Absent,
    Reserved,
    Active,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewAction {
    Activate,
    Renew,
    Close,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn accessible(a: &Access) -> bool {
    (((a.authenticated && a.exposed_root) && a.allowed_path) && a.confined_handle) && a.supported_entry
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn observe(reachable: bool, present: bool, stable: bool) -> Observation {
    if !reachable {
        Observation::Unavailable
    } else if !present {
        Observation::Missing
    } else if !stable {
        Observation::Changed
    } else {
        Observation::Observed
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn request_allowed(x: Request) -> bool {
    match x {
        Request::Metadata => true,
        Request::Content(ExpectedVersion::Matching) => true,
        Request::Content(_) => false,
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn permitted(a: &Access, o: Observation, r: Request) -> bool {
    accessible(a) && ((o == Observation::Observed) && request_allowed(r))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn bytes_readable(a: &Access, o: Observation, x: Request) -> bool {
    match x {
        Request::Metadata => false,
        Request::Content(a_1) => permitted(a, o, Request::Content(a_1)),
    }
}

/// Existing-ID transitions are atomic; authentication and expiry remain adapter facts.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn view_step(x: ViewState, x_1: ViewAction) -> Option<ViewState> {
    match (x, x_1) {
        (_, ViewAction::Close) => Some(ViewState::Absent),
        (ViewState::Reserved, ViewAction::Activate) => Some(ViewState::Active),
        (ViewState::Active, ViewAction::Activate) => Some(ViewState::Active),
        (ViewState::Active, ViewAction::Renew) => Some(ViewState::Active),
        (_, _) => None,
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn view_authorizes(x: ViewState) -> bool {
    match x {
        ViewState::Active => true,
        _ => false,
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Access {
    fn read(value: &serde_json::Value) -> Self {
        Self { authenticated: crate::test_lean::Case::read(&value[0]), exposed_root: crate::test_lean::Case::read(&value[1]), allowed_path: crate::test_lean::Case::read(&value[2]), confined_handle: crate::test_lean::Case::read(&value[3]), supported_entry: crate::test_lean::Case::read(&value[4]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.authenticated), crate::test_lean::Case::show(&self.exposed_root), crate::test_lean::Case::show(&self.allowed_path), crate::test_lean::Case::show(&self.confined_handle), crate::test_lean::Case::show(&self.supported_entry)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Observation {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Unavailable" => Self::Unavailable,
            "Missing" => Self::Missing,
            "Changed" => Self::Changed,
            "Observed" => Self::Observed,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Unavailable => serde_json::json!(["Unavailable"]),
            Self::Missing => serde_json::json!(["Missing"]),
            Self::Changed => serde_json::json!(["Changed"]),
            Self::Observed => serde_json::json!(["Observed"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for ExpectedVersion {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Absent" => Self::Absent,
            "Invalid" => Self::Invalid,
            "Different" => Self::Different,
            "Matching" => Self::Matching,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Absent => serde_json::json!(["Absent"]),
            Self::Invalid => serde_json::json!(["Invalid"]),
            Self::Different => serde_json::json!(["Different"]),
            Self::Matching => serde_json::json!(["Matching"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Request {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Metadata" => Self::Metadata,
            "Content" => Self::Content(crate::test_lean::Case::read(&value[1])),
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Metadata => serde_json::json!(["Metadata"]),
            Self::Content(a0) => serde_json::json!(["Content", crate::test_lean::Case::show(a0)]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for ViewState {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Absent" => Self::Absent,
            "Reserved" => Self::Reserved,
            "Active" => Self::Active,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Absent => serde_json::json!(["Absent"]),
            Self::Reserved => serde_json::json!(["Reserved"]),
            Self::Active => serde_json::json!(["Active"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for ViewAction {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Activate" => Self::Activate,
            "Renew" => Self::Renew,
            "Close" => Self::Close,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Activate => serde_json::json!(["Activate"]),
            Self::Renew => serde_json::json!(["Renew"]),
            Self::Close => serde_json::json!(["Close"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "accessible" => accessible(&<Access>::read(&args[0])).show(),
        "observe" => observe(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "request_allowed" => request_allowed(Case::read(&args[0])).show(),
        "permitted" => permitted(&<Access>::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "bytes_readable" => bytes_readable(&<Access>::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "view_step" => view_step(Case::read(&args[0]), Case::read(&args[1])).show(),
        "view_authorizes" => view_authorizes(Case::read(&args[0])).show(),
        _ => return None,
    })
}
