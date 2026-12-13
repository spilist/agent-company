// Generated from journal/spec/Repository.lean.
/// Replacing the target can withdraw an unclaimed request. An uncertain claim blocks both actions.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn release_idle(current: bool, replacing: bool, status: &str) -> bool {
    current && ((((*status == *(&"idle".to_owned())) || (*status == *(&"confirmed".to_owned()))) || (*status == *(&"different".to_owned()))) || (replacing && (*status == *(&"requested".to_owned()))))
}

/// The first claim puts a release in doubt, even before contacting the provider.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn release_step(executor: bool, host: bool, current: bool, claiming: bool, status: &str) -> bool {
    ((executor && host) && current) && (*status == *(&(if claiming {
        "requested".to_owned()
    } else {
        "uncertain".to_owned()
    })))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn release_result(revision: &str, observed: &str) -> String {
    if *revision == *observed {
        "confirmed".to_owned()
    } else {
        "different".to_owned()
    }
}

/// File access requires the commander and a registered, locally mapped checkout.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn file_access(commander: bool, registered: bool, checkout: bool) -> bool {
    (commander && registered) && checkout
}

/// A new temporary terminal is limited to the commander, a single resolved registered
/// repository, its local checkout and a local Overlord daemon. Existing receipts are read separately.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn terminal_access(commander: bool, registered: bool, checkout: bool, local_daemon: bool, unambiguous: bool) -> bool {
    (((commander && registered) && checkout) && local_daemon) && unambiguous
}

/// Each filesystem component is normal and visible; the OS must separately refuse symlinks.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn file_component(normal: bool, hidden: bool) -> bool {
    normal && !hidden
}

/// The repository this checkout is, and the one every record made before repositories existed
/// belongs to.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn home() -> String {
    "ac".to_owned()
}

/// Words an address already uses in the place of a repository's name.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn reserved_slug(slug: &str) -> bool {
    ((*slug == *(&"other".to_owned())) || (*slug == *(&"design".to_owned()))) || (*slug == *(&"api".to_owned()))
}

/// Whether a name may be a repository's slug: lowercase letters, digits and single hyphens that
/// begin with a letter (`shape`, from the provider-kind grammar), and none of the words addresses
/// already use. A slug never holds a colon, so no board key is a slug.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn slug(shape: bool, name: &str) -> bool {
    shape && !reserved_slug(name)
}

/// The repository a task belongs to: the one it names, else its goal's, else the home repository.
/// A record made before repositories existed names none, so it belongs to the home repository without
/// being rewritten.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn repository_of(task: &Option<String>, mission: &Option<String>) -> String {
    match task {
        Some(named) => named.to_owned(),
        None => {
            match mission {
                Some(named_1) => named_1.to_owned(),
                None => home(),
            }
        }
    }
}

/// The key of an area's whiteboard: areas belong to a repository, and two repositories may name
/// the same area. The colon keeps it from being a slug.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn area_key(repository: &str, area: &str) -> String {
    [[["area:".to_owned(), repository.to_owned()].concat(), ":".to_owned()].concat(), area.to_owned()].concat()
}

/// A placement names a single entry in the goal repository's own catalogue.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn listed_area(area: &str, catalogue: &[String]) -> bool {
    (catalogue.iter().filter(|&x| (*x == *area)).cloned().collect::<Vec<_>>().len() as u64) == 1
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn may_place(commander: bool, main: bool, current: bool, listed: bool) -> bool {
    ((commander || main) && current) && listed
}

/// A revision marks an explicit edit, including clearing a name. Area moves preserve it.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn edits_title(revision: Option<u64>) -> bool {
    match revision {
        Some(_) => true,
        None => false,
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn valid_title_edit(revision: Option<u64>, current: u64, named: bool) -> bool {
    match revision {
        Some(val) => val == current,
        None => !named,
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn goal_title(revision: u64, current: u64, display: &Option<String>, original: &str) -> String {
    match display {
        Some(named) => {
            if revision == current {
                named.to_owned()
            } else {
                original.to_owned()
            }
        }
        None => original.to_owned(),
    }
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "release_idle" => release_idle(Case::read(&args[0]), Case::read(&args[1]), &<String>::read(&args[2])).show(),
        "release_step" => release_step(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), &<String>::read(&args[4])).show(),
        "release_result" => release_result(&<String>::read(&args[0]), &<String>::read(&args[1])).show(),
        "file_access" => file_access(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "terminal_access" => terminal_access(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4])).show(),
        "file_component" => file_component(Case::read(&args[0]), Case::read(&args[1])).show(),
        "home" => home().show(),
        "reserved_slug" => reserved_slug(&<String>::read(&args[0])).show(),
        "slug" => slug(Case::read(&args[0]), &<String>::read(&args[1])).show(),
        "repository_of" => repository_of(&<Option<String>>::read(&args[0]), &<Option<String>>::read(&args[1])).show(),
        "area_key" => area_key(&<String>::read(&args[0]), &<String>::read(&args[1])).show(),
        "listed_area" => listed_area(&<String>::read(&args[0]), &<Vec<String>>::read(&args[1])).show(),
        "may_place" => may_place(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "edits_title" => edits_title(Case::read(&args[0])).show(),
        "valid_title_edit" => valid_title_edit(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "goal_title" => goal_title(Case::read(&args[0]), Case::read(&args[1]), &<Option<String>>::read(&args[2]), &<String>::read(&args[3])).show(),
        _ => return None,
    })
}
