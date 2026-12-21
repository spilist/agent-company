// Generated from journal/spec/Compose.lean.
pub const RULES: &str = "Written text its author has not sent is a draft. A draft is kept outside the message record: it has no source and no digest, enters no conversation's coverage, starts no delivery, and is seen, changed, removed and sent only by the identity that wrote it. A change or removal names the revision it read and is refused when the draft changed since. A draft is sent by posting its message under the draft's id; it leaves exactly as stored and the post removes it. One identity keeps at most 200 drafts. A sent message is amended with a new nonblank text, and an answer to a question is never amended.\n";

/// A conversation fold belongs to the commander and the exact messages seen.
/// Reopening keeps the revision so an earlier write cannot win again.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn may_fold(commander: bool, same_messages: bool, same_revision: bool) -> bool {
    (commander && same_messages) && same_revision
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn folded(done: bool, same_messages: bool) -> bool {
    done && same_messages
}

/// A linked outcome settles its commander request only on the current text and
/// with an existing record: an answer needs its response, a refusal or resolution
/// needs a reason, work needs an accepted or cancelled task, and another kind does
/// not settle.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn outcome_handled(kind: &str, current: bool, present: bool, task_finished: bool, reasoned: bool) -> bool {
    (current && present) && (if *kind == *(&"answered".to_owned()) {
        true
    } else if (*kind == *(&"declined".to_owned())) || (*kind == *(&"resolved".to_owned())) {
        reasoned
    } else if *kind == *(&"work".to_owned()) {
        task_finished
    } else {
        false
    })
}

/// The most drafts one identity keeps; a draft holds at most one message's bytes.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn draft_limit() -> u64 {
    200
}

/// What becomes of a request to keep, change, remove or send a draft.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Draft {
    Accepted,
    Foreign,
    Stale,
    Spent,
    Full,
}

/// A draft belongs to the identity that wrote it, and only that identity sees it.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn mine(owner: &str, viewer: &str) -> bool {
    *owner == *viewer
}

/// Keeping a draft under an id. `stored` is the revision the id holds now, `own` whether the
/// requester wrote it, `expected` the revision the requester last read (zero for a new draft), `count`
/// the drafts the requester keeps and `spent` whether a request was already recorded under the id.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn keep(stored: Option<u64>, own: bool, expected: u64, count: u64, spent: bool) -> Draft {
    match stored {
        Some(revision) => {
            if !own {
                Draft::Foreign
            } else if !(revision == expected) {
                Draft::Stale
            } else {
                Draft::Accepted
            }
        }
        None => {
            if spent {
                Draft::Spent
            } else if !(expected == 0) {
                Draft::Stale
            } else if draft_limit() <= count {
                Draft::Full
            } else {
                Draft::Accepted
            }
        }
    }
}

/// Removing a draft; one that is already gone stays gone.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn remove(stored: Option<u64>, own: bool, expected: u64) -> Draft {
    match stored {
        Some(revision) => {
            if !own {
                Draft::Foreign
            } else if !(revision == expected) {
                Draft::Stale
            } else {
                Draft::Accepted
            }
        }
        None => Draft::Accepted,
    }
}

/// Posting a message under a key. When the key names a draft, the draft leaves exactly as it is
/// stored, by its own author; any other key posts as before.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn post(drafted: bool, own: bool, same: bool) -> Draft {
    if !drafted {
        Draft::Accepted
    } else if !own {
        Draft::Foreign
    } else if !same {
        Draft::Stale
    } else {
        Draft::Accepted
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn draft_refusal(x: Draft) -> String {
    match x {
        Draft::Accepted => "".to_owned(),
        Draft::Foreign => "This draft belongs to another identity".to_owned(),
        Draft::Stale => "The draft changed elsewhere; read it again before changing or sending it".to_owned(),
        Draft::Spent => "A request was already recorded under this id; keep the draft under a new one".to_owned(),
        Draft::Full => "This identity keeps the most drafts allowed; send or remove some first".to_owned(),
    }
}

/// What becomes of a request to amend a sent message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Amending {
    Accepted,
    Answer,
    Blank,
    Unchanged,
}

/// A sent message takes a new text unless it answers a question, since work may already rest on
/// that answer, or the text is blank or the one it has.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn amending(answer: bool, blank: bool, unchanged: bool) -> Amending {
    if answer {
        Amending::Answer
    } else if blank {
        Amending::Blank
    } else if unchanged {
        Amending::Unchanged
    } else {
        Amending::Accepted
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn amending_refusal(x: Amending) -> String {
    match x {
        Amending::Accepted => "".to_owned(),
        Amending::Answer => "An answer to a question is not amended, because work may already rest on it. Post a message saying what changed; whoever asked replaces the question with a question that names it in supersedes, and that one is answered".to_owned(),
        Amending::Blank => "Message must contain 1 to 65536 bytes of nonblank text".to_owned(),
        Amending::Unchanged => "The amended text is the message's current text".to_owned(),
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Draft {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Accepted" => Self::Accepted,
            "Foreign" => Self::Foreign,
            "Stale" => Self::Stale,
            "Spent" => Self::Spent,
            "Full" => Self::Full,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Accepted => serde_json::json!(["Accepted"]),
            Self::Foreign => serde_json::json!(["Foreign"]),
            Self::Stale => serde_json::json!(["Stale"]),
            Self::Spent => serde_json::json!(["Spent"]),
            Self::Full => serde_json::json!(["Full"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Amending {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Accepted" => Self::Accepted,
            "Answer" => Self::Answer,
            "Blank" => Self::Blank,
            "Unchanged" => Self::Unchanged,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Accepted => serde_json::json!(["Accepted"]),
            Self::Answer => serde_json::json!(["Answer"]),
            Self::Blank => serde_json::json!(["Blank"]),
            Self::Unchanged => serde_json::json!(["Unchanged"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "may_fold" => may_fold(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "folded" => folded(Case::read(&args[0]), Case::read(&args[1])).show(),
        "outcome_handled" => outcome_handled(&<String>::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4])).show(),
        "draft_limit" => draft_limit().show(),
        "mine" => mine(&<String>::read(&args[0]), &<String>::read(&args[1])).show(),
        "keep" => keep(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4])).show(),
        "remove" => remove(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "post" => post(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "draft_refusal" => draft_refusal(Case::read(&args[0])).show(),
        "amending" => amending(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "amending_refusal" => amending_refusal(Case::read(&args[0])).show(),
        _ => return None,
    })
}
