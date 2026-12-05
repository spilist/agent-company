// Generated from journal/spec/Publication.lean.
pub const RULES: &str = "Publication recovery checks the current accepted task and previous adoption before inspecting the planned file.\n\n| Current task | Same previous adoption | File | Decision |\n|---|---|---|---|\n| false | false | Missing | Superseded |\n| false | false | Matching | Superseded |\n| false | false | Different | Superseded |\n| false | true | Missing | Superseded |\n| false | true | Matching | Superseded |\n| false | true | Different | Superseded |\n| true | false | Missing | Superseded |\n| true | false | Matching | Superseded |\n| true | false | Different | Superseded |\n| true | true | Missing | Write |\n| true | true | Matching | Adopt |\n| true | true | Different | Conflict |\n";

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
pub fn decide(current: bool, previous: bool, file: File) -> Decision {
    match (current, previous, file) {
        (false, false, File::Missing) => Decision::Superseded,
        (false, false, File::Matching) => Decision::Superseded,
        (false, false, File::Different) => Decision::Superseded,
        (false, true, File::Missing) => Decision::Superseded,
        (false, true, File::Matching) => Decision::Superseded,
        (false, true, File::Different) => Decision::Superseded,
        (true, false, File::Missing) => Decision::Superseded,
        (true, false, File::Matching) => Decision::Superseded,
        (true, false, File::Different) => Decision::Superseded,
        (true, true, File::Missing) => Decision::Write,
        (true, true, File::Matching) => Decision::Adopt,
        (true, true, File::Different) => Decision::Conflict,
    }
}
