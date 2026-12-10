// Generated from journal/spec/Repository.lean.
/// The repository this checkout is, and the one every record made before repositories existed
/// belongs to.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn home() -> String {
    "ac".to_owned()
}

/// Words an address already uses in the place of a repository's name.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn reserved_slug(slug: &str) -> bool {
    ((*slug == *(&"other".to_owned())) || (*slug == *(&"design".to_owned()))) || (*slug == *(&"api".to_owned()))
}

/// Whether a name may be a repository's slug: lowercase letters, digits and single hyphens that
/// begin with a letter (`shape`, from the provider-kind grammar), and none of the words addresses
/// already use. A slug never holds a colon, so no board key is a slug.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn slug(shape: bool, name: &str) -> bool {
    shape && !reserved_slug(name)
}

/// The repository a task belongs to: the one it names, else its goal's, else the home repository.
/// A record made before repositories existed names none, so it belongs to the home repository without
/// being rewritten.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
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
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn area_key(repository: &str, area: &str) -> String {
    [[["area:".to_owned(), repository.to_owned()].concat(), ":".to_owned()].concat(), area.to_owned()].concat()
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "home" => home().show(),
        "reserved_slug" => reserved_slug(&<String>::read(&args[0])).show(),
        "slug" => slug(Case::read(&args[0]), &<String>::read(&args[1])).show(),
        "repository_of" => repository_of(&<Option<String>>::read(&args[0]), &<Option<String>>::read(&args[1])).show(),
        "area_key" => area_key(&<String>::read(&args[0]), &<String>::read(&args[1])).show(),
        _ => return None,
    })
}
