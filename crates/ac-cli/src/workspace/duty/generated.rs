// Generated from workspace/duty/spec/Duty.lean.
pub const RULES: &str = "An occurrence of a standing condition begins when the condition is seen at attention, or has stayed unknown longer than the time its reporter states. It ends when the condition is reported fine or is no longer reported. A passage through unknown does not end it, so attention, unknown and attention again are one occurrence. Its owner is the session named in the reporter's check file unless that session is unknown, gone or main, in which case it has none. The reporter tells the owner once per occurrence, tells main once when there is no owner, and tells nobody about an occurrence that was told or has ended. The board shows an open occurrence as waiting until an owner has been told.\n";
pub const DEFAULT_UNKNOWN_SECONDS: u64 = 900;
pub const MAXIMUM_UNKNOWN_SECONDS: u64 = 86400;
pub const COUNT_DAYS: u64 = 7;
pub const KEPT_DAYS: u64 = 35;
pub const KEPT_ROWS: u64 = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    Ok,
    Attention,
    Unknown,
    Absent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    Attention,
    Unknown,
}

impl Cause {
    pub fn name(self) -> &'static str {
        match self {
            Self::Attention => "attention",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    None,
    Begin(Cause),
    Finish,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Telling {
    Nothing,
    Owner,
    Main,
}

pub fn valid_unknown_seconds(seconds: u64) -> bool {
    (1..=MAXIMUM_UNKNOWN_SECONDS).contains(&seconds)
}

/// Unknown has lasted once it is older than the stated time.
pub fn lasting(age_seconds: u64, limit_seconds: u64) -> bool {
    limit_seconds < age_seconds
}

/// What one sight of a condition does to its occurrence.
#[rustfmt::skip]
pub fn change(active: bool, seen: Seen, lasted: bool) -> Change {
    match (active, seen, lasted) {
        (false, Seen::Ok, false) => Change::None,
        (false, Seen::Ok, true) => Change::None,
        (false, Seen::Attention, false) => Change::Begin(Cause::Attention),
        (false, Seen::Attention, true) => Change::Begin(Cause::Attention),
        (false, Seen::Unknown, false) => Change::None,
        (false, Seen::Unknown, true) => Change::Begin(Cause::Unknown),
        (false, Seen::Absent, false) => Change::None,
        (false, Seen::Absent, true) => Change::None,
        (true, Seen::Ok, false) => Change::Finish,
        (true, Seen::Ok, true) => Change::Finish,
        (true, Seen::Attention, false) => Change::None,
        (true, Seen::Attention, true) => Change::None,
        (true, Seen::Unknown, false) => Change::None,
        (true, Seen::Unknown, true) => Change::None,
        (true, Seen::Absent, false) => Change::Finish,
        (true, Seen::Absent, true) => Change::Finish,
    }
}

/// Whether the session a check names owns its occurrences.
#[rustfmt::skip]
pub fn owner(named: bool, known: bool, gone: bool, main: bool) -> bool {
    match (named, known, gone, main) {
        (false, false, false, false) => false,
        (false, false, false, true) => false,
        (false, false, true, false) => false,
        (false, false, true, true) => false,
        (false, true, false, false) => false,
        (false, true, false, true) => false,
        (false, true, true, false) => false,
        (false, true, true, true) => false,
        (true, false, false, false) => false,
        (true, false, false, true) => false,
        (true, false, true, false) => false,
        (true, false, true, true) => false,
        (true, true, false, false) => true,
        (true, true, false, true) => false,
        (true, true, true, false) => false,
        (true, true, true, true) => false,
    }
}

/// Whom the reporter tells about an occurrence.
#[rustfmt::skip]
pub fn tell(active: bool, told: bool, owned: bool) -> Telling {
    match (active, told, owned) {
        (false, false, false) => Telling::Nothing,
        (false, false, true) => Telling::Nothing,
        (false, true, false) => Telling::Nothing,
        (false, true, true) => Telling::Nothing,
        (true, false, false) => Telling::Main,
        (true, false, true) => Telling::Owner,
        (true, true, false) => Telling::Nothing,
        (true, true, true) => Telling::Nothing,
    }
}

/// Whether the board shows an occurrence as waiting.
#[rustfmt::skip]
pub fn waiting(active: bool, told_owner: bool) -> bool {
    match (active, told_owner) {
        (false, false) => false,
        (false, true) => false,
        (true, false) => true,
        (true, true) => false,
    }
}
