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
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn decide(current: bool, previous: bool, covered: bool, authorized: bool, reviewed: bool, file: File) -> Decision {
    if (((current && previous) && covered) && authorized) && reviewed {
        match file {
            File::Missing => Decision::Write,
            File::Matching => Decision::Adopt,
            File::Different => Decision::Conflict,
        }
    } else {
        Decision::Superseded
    }
}

/// How an adopted conclusion reads: verified only while it is current, and otherwise by the first
/// thing that stands against it: its file, then its basis, then coverage that was never recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    Verified,
    Unverified(Option<File>),
    Outdated,
    Historical,
}

/// `file` is `none` when the file could not be observed; `covered` says the adoption recorded
/// the conversation it covered.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn reading(current: bool, file: Option<File>, covered: bool) -> Reading {
    if current {
        Reading::Verified
    } else if !(file == Some(File::Matching)) {
        Reading::Unverified(file)
    } else if covered {
        Reading::Outdated
    } else {
        Reading::Historical
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn file_word(x: File) -> String {
    match x {
        File::Missing => "missing".to_owned(),
        File::Matching => "matching".to_owned(),
        File::Different => "different".to_owned(),
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn reading_label(x: Reading) -> String {
    match x {
        Reading::Verified => "Current · verified".to_owned(),
        Reading::Unverified(a) => {
            [["File ".to_owned(), (match a {
                Some(f) => file_word(f),
                None => "unavailable".to_owned(),
            })].concat(), " · unverified".to_owned()].concat()
        }
        Reading::Outdated => "Outdated · input or evidence changed".to_owned(),
        Reading::Historical => "Historical · coverage unknown".to_owned(),
    }
}

/// The words an adopted conclusion is shown with.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn conclusion_label(current: bool, file: Option<File>, covered: bool) -> String {
    reading_label(reading(current, file, covered))
}

/// A proposal is offered for adoption only on its current basis and with its required critique.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn proposal_label(current: bool, ready: bool) -> String {
    if !current {
        "Historical proposal".to_owned()
    } else if ready {
        "Ready for adoption".to_owned()
    } else {
        "Independent critique incomplete".to_owned()
    }
}

/// `required` is the number of independent critiques the proposal selected, if it recorded one.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn critique_label(required: Option<u64>, ready: bool) -> String {
    if required == Some(0) {
        "Independent critique not selected".to_owned()
    } else if ready {
        "Required critique recorded".to_owned()
    } else {
        "Required critique incomplete".to_owned()
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for File {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Missing" => Self::Missing,
            "Matching" => Self::Matching,
            "Different" => Self::Different,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Missing => serde_json::json!(["Missing"]),
            Self::Matching => serde_json::json!(["Matching"]),
            Self::Different => serde_json::json!(["Different"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Decision {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Write" => Self::Write,
            "Adopt" => Self::Adopt,
            "Conflict" => Self::Conflict,
            "Superseded" => Self::Superseded,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Write => serde_json::json!(["Write"]),
            Self::Adopt => serde_json::json!(["Adopt"]),
            Self::Conflict => serde_json::json!(["Conflict"]),
            Self::Superseded => serde_json::json!(["Superseded"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Reading {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Verified" => Self::Verified,
            "Unverified" => Self::Unverified(crate::test_lean::Case::read(&value[1])),
            "Outdated" => Self::Outdated,
            "Historical" => Self::Historical,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Verified => serde_json::json!(["Verified"]),
            Self::Unverified(a0) => serde_json::json!(["Unverified", crate::test_lean::Case::show(a0)]),
            Self::Outdated => serde_json::json!(["Outdated"]),
            Self::Historical => serde_json::json!(["Historical"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "decide" => decide(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5])).show(),
        "reading" => reading(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "file_word" => file_word(Case::read(&args[0])).show(),
        "reading_label" => reading_label(Case::read(&args[0])).show(),
        "conclusion_label" => conclusion_label(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "proposal_label" => proposal_label(Case::read(&args[0]), Case::read(&args[1])).show(),
        "critique_label" => critique_label(Case::read(&args[0]), Case::read(&args[1])).show(),
        _ => return None,
    })
}
