// Generated from workspace/duty/spec/Duty.lean.
pub const RULES: &str = "An occurrence of a standing condition begins when the condition is seen at attention, or has stayed unknown longer than the time its reporter states. It ends when the condition has been reported fine for the settle time its reporter states, or is no longer reported. A passage through unknown or a shorter flap to fine does not end it. Its owner is the session named in the reporter's check file unless that session is unknown, gone or main, in which case it has none. The reporter tells the owner once per occurrence, tells main once when there is no owner, and tells nobody about an occurrence that was told or has ended. A reporter that stays silent longer than its stated time is one outage, whatever the number of its conditions, and the controller tells main once per outage. The board says beside an open occurrence whether an owner was told, main was told or nobody yet.\n";
pub const DEFAULT_UNKNOWN_SECONDS: u64 = 900;
pub const MAXIMUM_UNKNOWN_SECONDS: u64 = 86400;
pub const DEFAULT_SETTLE_SECONDS: u64 = 300;
pub const MAXIMUM_SETTLE_SECONDS: u64 = 86400;
pub const COUNT_DAYS: u64 = 7;
pub const KEPT_DAYS: u64 = 35;
pub const KEPT_ROWS: u64 = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    Ok,
    Attention,
    Unknown,
    Silent,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    Owner,
    Main,
    Waiting,
}

pub fn valid_settle_seconds(seconds: u64) -> bool {
    seconds <= MAXIMUM_SETTLE_SECONDS
}

/// Fine has settled once it has been reported for the stated time.
pub fn settling(age_seconds: u64, limit_seconds: u64) -> bool {
    limit_seconds <= age_seconds
}

/// Whether the record keeps an ended occurrence of this age and rank among the newest.
pub fn kept(age_days: u64, rank: u64) -> bool {
    age_days <= KEPT_DAYS && rank < KEPT_ROWS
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
pub fn change(active: bool, seen: Seen, lasted: bool, settled: bool) -> Change {
    match (active, seen, lasted, settled) {
        (false, Seen::Ok, false, false) => Change::None,
        (false, Seen::Ok, false, true) => Change::None,
        (false, Seen::Ok, true, false) => Change::None,
        (false, Seen::Ok, true, true) => Change::None,
        (false, Seen::Attention, false, false) => Change::Begin(Cause::Attention),
        (false, Seen::Attention, false, true) => Change::Begin(Cause::Attention),
        (false, Seen::Attention, true, false) => Change::Begin(Cause::Attention),
        (false, Seen::Attention, true, true) => Change::Begin(Cause::Attention),
        (false, Seen::Unknown, false, false) => Change::None,
        (false, Seen::Unknown, false, true) => Change::None,
        (false, Seen::Unknown, true, false) => Change::Begin(Cause::Unknown),
        (false, Seen::Unknown, true, true) => Change::Begin(Cause::Unknown),
        (false, Seen::Silent, false, false) => Change::None,
        (false, Seen::Silent, false, true) => Change::None,
        (false, Seen::Silent, true, false) => Change::None,
        (false, Seen::Silent, true, true) => Change::None,
        (false, Seen::Absent, false, false) => Change::None,
        (false, Seen::Absent, false, true) => Change::None,
        (false, Seen::Absent, true, false) => Change::None,
        (false, Seen::Absent, true, true) => Change::None,
        (true, Seen::Ok, false, false) => Change::None,
        (true, Seen::Ok, false, true) => Change::Finish,
        (true, Seen::Ok, true, false) => Change::None,
        (true, Seen::Ok, true, true) => Change::Finish,
        (true, Seen::Attention, false, false) => Change::None,
        (true, Seen::Attention, false, true) => Change::None,
        (true, Seen::Attention, true, false) => Change::None,
        (true, Seen::Attention, true, true) => Change::None,
        (true, Seen::Unknown, false, false) => Change::None,
        (true, Seen::Unknown, false, true) => Change::None,
        (true, Seen::Unknown, true, false) => Change::None,
        (true, Seen::Unknown, true, true) => Change::None,
        (true, Seen::Silent, false, false) => Change::None,
        (true, Seen::Silent, false, true) => Change::None,
        (true, Seen::Silent, true, false) => Change::None,
        (true, Seen::Silent, true, true) => Change::None,
        (true, Seen::Absent, false, false) => Change::Finish,
        (true, Seen::Absent, false, true) => Change::Finish,
        (true, Seen::Absent, true, false) => Change::Finish,
        (true, Seen::Absent, true, true) => Change::Finish,
    }
}

/// What the controller's sight of a reporter does to that reporter's outage.
#[rustfmt::skip]
pub fn outage(active: bool, silent: bool, lasted: bool) -> Change {
    match (active, silent, lasted) {
        (false, false, false) => Change::None,
        (false, false, true) => Change::None,
        (false, true, false) => Change::None,
        (false, true, true) => Change::Begin(Cause::Unknown),
        (true, false, false) => Change::Finish,
        (true, false, true) => Change::Finish,
        (true, true, false) => Change::None,
        (true, true, true) => Change::None,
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

/// Where an open occurrence stands.
#[rustfmt::skip]
pub fn placed(told: bool, to_main: bool) -> Placement {
    match (told, to_main) {
        (false, false) => Placement::Waiting,
        (false, true) => Placement::Waiting,
        (true, false) => Placement::Owner,
        (true, true) => Placement::Main,
    }
}

/// What the board says beside an open occurrence; an owner's name follows the owner label.
#[rustfmt::skip]
pub fn label(outage: bool, placement: Placement) -> &'static str {
    match (outage, placement) {
        (false, Placement::Owner) => "told",
        (false, Placement::Main) => "no owner · raised to main",
        (false, Placement::Waiting) => "no owner · waiting",
        (true, Placement::Owner) => "told",
        (true, Placement::Main) => "reporter silent · raised to main",
        (true, Placement::Waiting) => "reporter silent · waiting",
    }
}
