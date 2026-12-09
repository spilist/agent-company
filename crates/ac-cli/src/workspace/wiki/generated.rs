// Generated from journal/spec/Publication.lean.
pub const RULES: &str = "Publication recovery rechecks the current target/task, previous adoption, exact conversation coverage, original authority and required independent review before writing or adopting the planned file. Missing facts, including legacy unknown coverage, cannot authorize adoption. A completed historical receipt is not a new pending effect.\n\n| Current basis | Same previous | Coverage current | Authority valid | Review ready | File | Decision |\n|---|---|---|---|---|---|---|\n| false | false | false | false | false | Missing | Superseded |\n| false | false | false | false | false | Matching | Superseded |\n| false | false | false | false | false | Different | Superseded |\n| false | false | false | false | true | Missing | Superseded |\n| false | false | false | false | true | Matching | Superseded |\n| false | false | false | false | true | Different | Superseded |\n| false | false | false | true | false | Missing | Superseded |\n| false | false | false | true | false | Matching | Superseded |\n| false | false | false | true | false | Different | Superseded |\n| false | false | false | true | true | Missing | Superseded |\n| false | false | false | true | true | Matching | Superseded |\n| false | false | false | true | true | Different | Superseded |\n| false | false | true | false | false | Missing | Superseded |\n| false | false | true | false | false | Matching | Superseded |\n| false | false | true | false | false | Different | Superseded |\n| false | false | true | false | true | Missing | Superseded |\n| false | false | true | false | true | Matching | Superseded |\n| false | false | true | false | true | Different | Superseded |\n| false | false | true | true | false | Missing | Superseded |\n| false | false | true | true | false | Matching | Superseded |\n| false | false | true | true | false | Different | Superseded |\n| false | false | true | true | true | Missing | Superseded |\n| false | false | true | true | true | Matching | Superseded |\n| false | false | true | true | true | Different | Superseded |\n| false | true | false | false | false | Missing | Superseded |\n| false | true | false | false | false | Matching | Superseded |\n| false | true | false | false | false | Different | Superseded |\n| false | true | false | false | true | Missing | Superseded |\n| false | true | false | false | true | Matching | Superseded |\n| false | true | false | false | true | Different | Superseded |\n| false | true | false | true | false | Missing | Superseded |\n| false | true | false | true | false | Matching | Superseded |\n| false | true | false | true | false | Different | Superseded |\n| false | true | false | true | true | Missing | Superseded |\n| false | true | false | true | true | Matching | Superseded |\n| false | true | false | true | true | Different | Superseded |\n| false | true | true | false | false | Missing | Superseded |\n| false | true | true | false | false | Matching | Superseded |\n| false | true | true | false | false | Different | Superseded |\n| false | true | true | false | true | Missing | Superseded |\n| false | true | true | false | true | Matching | Superseded |\n| false | true | true | false | true | Different | Superseded |\n| false | true | true | true | false | Missing | Superseded |\n| false | true | true | true | false | Matching | Superseded |\n| false | true | true | true | false | Different | Superseded |\n| false | true | true | true | true | Missing | Superseded |\n| false | true | true | true | true | Matching | Superseded |\n| false | true | true | true | true | Different | Superseded |\n| true | false | false | false | false | Missing | Superseded |\n| true | false | false | false | false | Matching | Superseded |\n| true | false | false | false | false | Different | Superseded |\n| true | false | false | false | true | Missing | Superseded |\n| true | false | false | false | true | Matching | Superseded |\n| true | false | false | false | true | Different | Superseded |\n| true | false | false | true | false | Missing | Superseded |\n| true | false | false | true | false | Matching | Superseded |\n| true | false | false | true | false | Different | Superseded |\n| true | false | false | true | true | Missing | Superseded |\n| true | false | false | true | true | Matching | Superseded |\n| true | false | false | true | true | Different | Superseded |\n| true | false | true | false | false | Missing | Superseded |\n| true | false | true | false | false | Matching | Superseded |\n| true | false | true | false | false | Different | Superseded |\n| true | false | true | false | true | Missing | Superseded |\n| true | false | true | false | true | Matching | Superseded |\n| true | false | true | false | true | Different | Superseded |\n| true | false | true | true | false | Missing | Superseded |\n| true | false | true | true | false | Matching | Superseded |\n| true | false | true | true | false | Different | Superseded |\n| true | false | true | true | true | Missing | Superseded |\n| true | false | true | true | true | Matching | Superseded |\n| true | false | true | true | true | Different | Superseded |\n| true | true | false | false | false | Missing | Superseded |\n| true | true | false | false | false | Matching | Superseded |\n| true | true | false | false | false | Different | Superseded |\n| true | true | false | false | true | Missing | Superseded |\n| true | true | false | false | true | Matching | Superseded |\n| true | true | false | false | true | Different | Superseded |\n| true | true | false | true | false | Missing | Superseded |\n| true | true | false | true | false | Matching | Superseded |\n| true | true | false | true | false | Different | Superseded |\n| true | true | false | true | true | Missing | Superseded |\n| true | true | false | true | true | Matching | Superseded |\n| true | true | false | true | true | Different | Superseded |\n| true | true | true | false | false | Missing | Superseded |\n| true | true | true | false | false | Matching | Superseded |\n| true | true | true | false | false | Different | Superseded |\n| true | true | true | false | true | Missing | Superseded |\n| true | true | true | false | true | Matching | Superseded |\n| true | true | true | false | true | Different | Superseded |\n| true | true | true | true | false | Missing | Superseded |\n| true | true | true | true | false | Matching | Superseded |\n| true | true | true | true | false | Different | Superseded |\n| true | true | true | true | true | Missing | Write |\n| true | true | true | true | true | Matching | Adopt |\n| true | true | true | true | true | Different | Conflict |\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum File {
    Missing,
    Matching,
    Different,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Write,
    Adopt,
    Conflict,
    Superseded,
}

#[rustfmt::skip]
pub fn decide(current: bool, previous: bool, covered: bool, authorized: bool, reviewed: bool, file: File) -> Decision {
    match (current, previous, covered, authorized, reviewed, file) {
        (false, false, false, false, false, File::Missing) => Decision::Superseded,
        (false, false, false, false, false, File::Matching) => Decision::Superseded,
        (false, false, false, false, false, File::Different) => Decision::Superseded,
        (false, false, false, false, true, File::Missing) => Decision::Superseded,
        (false, false, false, false, true, File::Matching) => Decision::Superseded,
        (false, false, false, false, true, File::Different) => Decision::Superseded,
        (false, false, false, true, false, File::Missing) => Decision::Superseded,
        (false, false, false, true, false, File::Matching) => Decision::Superseded,
        (false, false, false, true, false, File::Different) => Decision::Superseded,
        (false, false, false, true, true, File::Missing) => Decision::Superseded,
        (false, false, false, true, true, File::Matching) => Decision::Superseded,
        (false, false, false, true, true, File::Different) => Decision::Superseded,
        (false, false, true, false, false, File::Missing) => Decision::Superseded,
        (false, false, true, false, false, File::Matching) => Decision::Superseded,
        (false, false, true, false, false, File::Different) => Decision::Superseded,
        (false, false, true, false, true, File::Missing) => Decision::Superseded,
        (false, false, true, false, true, File::Matching) => Decision::Superseded,
        (false, false, true, false, true, File::Different) => Decision::Superseded,
        (false, false, true, true, false, File::Missing) => Decision::Superseded,
        (false, false, true, true, false, File::Matching) => Decision::Superseded,
        (false, false, true, true, false, File::Different) => Decision::Superseded,
        (false, false, true, true, true, File::Missing) => Decision::Superseded,
        (false, false, true, true, true, File::Matching) => Decision::Superseded,
        (false, false, true, true, true, File::Different) => Decision::Superseded,
        (false, true, false, false, false, File::Missing) => Decision::Superseded,
        (false, true, false, false, false, File::Matching) => Decision::Superseded,
        (false, true, false, false, false, File::Different) => Decision::Superseded,
        (false, true, false, false, true, File::Missing) => Decision::Superseded,
        (false, true, false, false, true, File::Matching) => Decision::Superseded,
        (false, true, false, false, true, File::Different) => Decision::Superseded,
        (false, true, false, true, false, File::Missing) => Decision::Superseded,
        (false, true, false, true, false, File::Matching) => Decision::Superseded,
        (false, true, false, true, false, File::Different) => Decision::Superseded,
        (false, true, false, true, true, File::Missing) => Decision::Superseded,
        (false, true, false, true, true, File::Matching) => Decision::Superseded,
        (false, true, false, true, true, File::Different) => Decision::Superseded,
        (false, true, true, false, false, File::Missing) => Decision::Superseded,
        (false, true, true, false, false, File::Matching) => Decision::Superseded,
        (false, true, true, false, false, File::Different) => Decision::Superseded,
        (false, true, true, false, true, File::Missing) => Decision::Superseded,
        (false, true, true, false, true, File::Matching) => Decision::Superseded,
        (false, true, true, false, true, File::Different) => Decision::Superseded,
        (false, true, true, true, false, File::Missing) => Decision::Superseded,
        (false, true, true, true, false, File::Matching) => Decision::Superseded,
        (false, true, true, true, false, File::Different) => Decision::Superseded,
        (false, true, true, true, true, File::Missing) => Decision::Superseded,
        (false, true, true, true, true, File::Matching) => Decision::Superseded,
        (false, true, true, true, true, File::Different) => Decision::Superseded,
        (true, false, false, false, false, File::Missing) => Decision::Superseded,
        (true, false, false, false, false, File::Matching) => Decision::Superseded,
        (true, false, false, false, false, File::Different) => Decision::Superseded,
        (true, false, false, false, true, File::Missing) => Decision::Superseded,
        (true, false, false, false, true, File::Matching) => Decision::Superseded,
        (true, false, false, false, true, File::Different) => Decision::Superseded,
        (true, false, false, true, false, File::Missing) => Decision::Superseded,
        (true, false, false, true, false, File::Matching) => Decision::Superseded,
        (true, false, false, true, false, File::Different) => Decision::Superseded,
        (true, false, false, true, true, File::Missing) => Decision::Superseded,
        (true, false, false, true, true, File::Matching) => Decision::Superseded,
        (true, false, false, true, true, File::Different) => Decision::Superseded,
        (true, false, true, false, false, File::Missing) => Decision::Superseded,
        (true, false, true, false, false, File::Matching) => Decision::Superseded,
        (true, false, true, false, false, File::Different) => Decision::Superseded,
        (true, false, true, false, true, File::Missing) => Decision::Superseded,
        (true, false, true, false, true, File::Matching) => Decision::Superseded,
        (true, false, true, false, true, File::Different) => Decision::Superseded,
        (true, false, true, true, false, File::Missing) => Decision::Superseded,
        (true, false, true, true, false, File::Matching) => Decision::Superseded,
        (true, false, true, true, false, File::Different) => Decision::Superseded,
        (true, false, true, true, true, File::Missing) => Decision::Superseded,
        (true, false, true, true, true, File::Matching) => Decision::Superseded,
        (true, false, true, true, true, File::Different) => Decision::Superseded,
        (true, true, false, false, false, File::Missing) => Decision::Superseded,
        (true, true, false, false, false, File::Matching) => Decision::Superseded,
        (true, true, false, false, false, File::Different) => Decision::Superseded,
        (true, true, false, false, true, File::Missing) => Decision::Superseded,
        (true, true, false, false, true, File::Matching) => Decision::Superseded,
        (true, true, false, false, true, File::Different) => Decision::Superseded,
        (true, true, false, true, false, File::Missing) => Decision::Superseded,
        (true, true, false, true, false, File::Matching) => Decision::Superseded,
        (true, true, false, true, false, File::Different) => Decision::Superseded,
        (true, true, false, true, true, File::Missing) => Decision::Superseded,
        (true, true, false, true, true, File::Matching) => Decision::Superseded,
        (true, true, false, true, true, File::Different) => Decision::Superseded,
        (true, true, true, false, false, File::Missing) => Decision::Superseded,
        (true, true, true, false, false, File::Matching) => Decision::Superseded,
        (true, true, true, false, false, File::Different) => Decision::Superseded,
        (true, true, true, false, true, File::Missing) => Decision::Superseded,
        (true, true, true, false, true, File::Matching) => Decision::Superseded,
        (true, true, true, false, true, File::Different) => Decision::Superseded,
        (true, true, true, true, false, File::Missing) => Decision::Superseded,
        (true, true, true, true, false, File::Matching) => Decision::Superseded,
        (true, true, true, true, false, File::Different) => Decision::Superseded,
        (true, true, true, true, true, File::Missing) => Decision::Write,
        (true, true, true, true, true, File::Matching) => Decision::Adopt,
        (true, true, true, true, true, File::Different) => Decision::Conflict,
    }
}

/// How an adopted conclusion reads; `file` is `None` when the file could not be observed.
#[rustfmt::skip]
pub fn reading(current: bool, file: Option<File>, covered: bool) -> &'static str {
    match (current, file, covered) {
        (false, None, false) => "File unavailable · unverified",
        (false, None, true) => "File unavailable · unverified",
        (false, Some(File::Missing), false) => "File missing · unverified",
        (false, Some(File::Missing), true) => "File missing · unverified",
        (false, Some(File::Matching), false) => "Historical · coverage unknown",
        (false, Some(File::Matching), true) => "Outdated · input or evidence changed",
        (false, Some(File::Different), false) => "File different · unverified",
        (false, Some(File::Different), true) => "File different · unverified",
        (true, None, false) => "Current · verified",
        (true, None, true) => "Current · verified",
        (true, Some(File::Missing), false) => "Current · verified",
        (true, Some(File::Missing), true) => "Current · verified",
        (true, Some(File::Matching), false) => "Current · verified",
        (true, Some(File::Matching), true) => "Current · verified",
        (true, Some(File::Different), false) => "Current · verified",
        (true, Some(File::Different), true) => "Current · verified",
    }
}

/// A proposal is offered for adoption only on its current basis and with its required critique.
#[rustfmt::skip]
pub fn proposal_label(current: bool, ready: bool) -> &'static str {
    match (current, ready) {
        (false, false) => "Historical proposal",
        (false, true) => "Historical proposal",
        (true, false) => "Independent critique incomplete",
        (true, true) => "Ready for adoption",
    }
}

/// `required` is the number of independent critiques the proposal selected, if it recorded one.
#[rustfmt::skip]
pub fn critique_label(required: Option<u8>, ready: bool) -> &'static str {
    match (required == Some(0), ready) {
        (true, false) => "Independent critique not selected",
        (true, true) => "Independent critique not selected",
        (false, false) => "Required critique incomplete",
        (false, true) => "Required critique recorded",
    }
}
