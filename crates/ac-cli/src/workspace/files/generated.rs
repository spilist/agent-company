// Generated from journal/spec/MachineFiles.lean.
pub const RULES: &str = "File reads require authenticated access, an exposed entry, an allowed path, a handle confined to its original anchor, and a supported entry type.\n\n| Request at a stable observation | Permitted | Returns bytes |\n|---|---|---|\n| Request::Metadata | true | false |\n| Request::Content(ExpectedVersion::Absent) | false | false |\n| Request::Content(ExpectedVersion::Invalid) | false | false |\n| Request::Content(ExpectedVersion::Different) | false | false |\n| Request::Content(ExpectedVersion::Matching) | true | true |\n\n| Existing viewer state | Operation | Result |\n|---|---|---|\n| Absent | Activate | Reject |\n| Absent | Renew | Reject |\n| Absent | Close | Absent |\n| Reserved | Activate | Active |\n| Reserved | Renew | Reject |\n| Reserved | Close | Absent |\n| Active | Activate | Active |\n| Active | Renew | Active |\n| Active | Close | Absent |\n";

#[derive(Debug, Clone, Copy)]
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
pub fn accessible(a: Access) -> bool {
    match (a.authenticated, a.exposed_root, a.allowed_path, a.confined_handle, a.supported_entry) {
        (false, false, false, false, false) => false,
        (false, false, false, false, true) => false,
        (false, false, false, true, false) => false,
        (false, false, false, true, true) => false,
        (false, false, true, false, false) => false,
        (false, false, true, false, true) => false,
        (false, false, true, true, false) => false,
        (false, false, true, true, true) => false,
        (false, true, false, false, false) => false,
        (false, true, false, false, true) => false,
        (false, true, false, true, false) => false,
        (false, true, false, true, true) => false,
        (false, true, true, false, false) => false,
        (false, true, true, false, true) => false,
        (false, true, true, true, false) => false,
        (false, true, true, true, true) => false,
        (true, false, false, false, false) => false,
        (true, false, false, false, true) => false,
        (true, false, false, true, false) => false,
        (true, false, false, true, true) => false,
        (true, false, true, false, false) => false,
        (true, false, true, false, true) => false,
        (true, false, true, true, false) => false,
        (true, false, true, true, true) => false,
        (true, true, false, false, false) => false,
        (true, true, false, false, true) => false,
        (true, true, false, true, false) => false,
        (true, true, false, true, true) => false,
        (true, true, true, false, false) => false,
        (true, true, true, false, true) => false,
        (true, true, true, true, false) => false,
        (true, true, true, true, true) => true,
    }
}

#[rustfmt::skip]
pub fn observe(reachable: bool, present: bool, stable: bool) -> Observation {
    match (reachable, present, stable) {
        (false, false, false) => Observation::Unavailable,
        (false, false, true) => Observation::Unavailable,
        (false, true, false) => Observation::Unavailable,
        (false, true, true) => Observation::Unavailable,
        (true, false, false) => Observation::Missing,
        (true, false, true) => Observation::Missing,
        (true, true, false) => Observation::Changed,
        (true, true, true) => Observation::Observed,
    }
}

#[rustfmt::skip]
pub fn permitted(a: Access, o: Observation, r: Request) -> bool {
    accessible(a) && match (o, r) {
        (Observation::Unavailable, Request::Metadata) => false,
        (Observation::Unavailable, Request::Content(ExpectedVersion::Absent)) => false,
        (Observation::Unavailable, Request::Content(ExpectedVersion::Invalid)) => false,
        (Observation::Unavailable, Request::Content(ExpectedVersion::Different)) => false,
        (Observation::Unavailable, Request::Content(ExpectedVersion::Matching)) => false,
        (Observation::Missing, Request::Metadata) => false,
        (Observation::Missing, Request::Content(ExpectedVersion::Absent)) => false,
        (Observation::Missing, Request::Content(ExpectedVersion::Invalid)) => false,
        (Observation::Missing, Request::Content(ExpectedVersion::Different)) => false,
        (Observation::Missing, Request::Content(ExpectedVersion::Matching)) => false,
        (Observation::Changed, Request::Metadata) => false,
        (Observation::Changed, Request::Content(ExpectedVersion::Absent)) => false,
        (Observation::Changed, Request::Content(ExpectedVersion::Invalid)) => false,
        (Observation::Changed, Request::Content(ExpectedVersion::Different)) => false,
        (Observation::Changed, Request::Content(ExpectedVersion::Matching)) => false,
        (Observation::Observed, Request::Metadata) => true,
        (Observation::Observed, Request::Content(ExpectedVersion::Absent)) => false,
        (Observation::Observed, Request::Content(ExpectedVersion::Invalid)) => false,
        (Observation::Observed, Request::Content(ExpectedVersion::Different)) => false,
        (Observation::Observed, Request::Content(ExpectedVersion::Matching)) => true,
    }
}

pub fn bytes_readable(a: Access, o: Observation, r: Request) -> bool {
    match r {
        Request::Metadata => false,
        Request::Content(_) => permitted(a, o, r),
    }
}

#[rustfmt::skip]
pub fn view_step(s: ViewState, a: ViewAction) -> Option<ViewState> {
    match (s, a) {
        (ViewState::Absent, ViewAction::Activate) => None,
        (ViewState::Absent, ViewAction::Renew) => None,
        (ViewState::Absent, ViewAction::Close) => Some(ViewState::Absent),
        (ViewState::Reserved, ViewAction::Activate) => Some(ViewState::Active),
        (ViewState::Reserved, ViewAction::Renew) => None,
        (ViewState::Reserved, ViewAction::Close) => Some(ViewState::Absent),
        (ViewState::Active, ViewAction::Activate) => Some(ViewState::Active),
        (ViewState::Active, ViewAction::Renew) => Some(ViewState::Active),
        (ViewState::Active, ViewAction::Close) => Some(ViewState::Absent),
    }
}

#[rustfmt::skip]
pub fn view_authorizes(s: ViewState) -> bool {
    match s {
        ViewState::Absent => false,
        ViewState::Reserved => false,
        ViewState::Active => true,
    }
}
