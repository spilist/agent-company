// Generated from docs/spec/Rules.lean, Relations.lean and Emit.lean.
use super::{Violation, at_most, choice, known_keys, nonempty_text, read, suffix_free, texts};
use serde_json::Value;

#[rustfmt::skip]
pub fn check_metadata(metadata: Option<&Value>) -> Vec<Violation> {
    let Some(doc) = metadata else { return Vec::new(); };
    let mut errors = Vec::new();
    if !read(doc, &[]).is_object() {
        errors.push(Violation::new("document.mapping", "Metadata must be a YAML mapping. Use named YAML properties when metadata is present. See docs/Documentation.md#metadata-and-links."));
    }
    if !(read(doc, &["relations"]).is_null() || read(doc, &["relations"]).is_array()) {
        errors.push(Violation::new("relation.list", "relations may be absent or null; otherwise it must be a YAML list. Put document relations in YAML list items; absent or null declares none. See docs/Documentation.md#metadata-and-links."));
    }
    if let Some(items) = read(doc, &["relations"]).as_array() {
        for item in items {
            errors.extend(check_relation(item));
        }
    }
    errors
}

#[rustfmt::skip]
pub fn check_adr(metadata: Option<&Value>) -> Vec<Violation> {
    let Some(doc) = metadata else { return vec![Violation::new("adr.frontmatter", "Metadata must be a YAML mapping. Start an ADR with --- followed by YAML metadata and a closing ---. See docs/Documentation.md#metadata-and-links.")]; };
    let mut errors = Vec::new();
    if !read(doc, &[]).is_object() {
        errors.push(Violation::new("document.mapping", "Metadata must be a YAML mapping. Use named YAML properties when metadata is present. See docs/Documentation.md#metadata-and-links."));
    }
    if !(read(doc, &["relations"]).is_null() || read(doc, &["relations"]).is_array()) {
        errors.push(Violation::new("relation.list", "relations may be absent or null; otherwise it must be a YAML list. Put document relations in YAML list items; absent or null declares none. See docs/Documentation.md#metadata-and-links."));
    }
    if !choice(read(doc, &["status"]), &["proposed", "accepted", "rejected", "superseded"]) {
        errors.push(Violation::new("adr.status", "status must be one of: proposed, accepted, rejected, superseded. Choose the decision's actual review state. See docs/Documentation.md#metadata-and-links."));
    }
    if !texts(read(doc, &["sources"]), 0) {
        errors.push(Violation::new("adr.sources", "sources must be a list of nonblank strings. Write source references as YAML list items. See docs/Documentation.md#metadata-and-links."));
    }
    if choice(read(doc, &["status"]), &["accepted"]) && !nonempty_text(read(doc, &["decided_on"])) {
        errors.push(Violation::new("adr.date", "decided_on must contain nonblank text. Record the decision date as a quoted string. See docs/Documentation.md#metadata-and-links."));
    }
    if choice(read(doc, &["status"]), &["accepted"]) && !texts(read(doc, &["sources"]), 1) {
        errors.push(Violation::new("adr.accepted-sources", "sources must be a nonempty list of nonblank strings. Link the discussion or evidence supporting this accepted decision. See docs/Documentation.md#metadata-and-links."));
    }
    if let Some(items) = read(doc, &["relations"]).as_array() {
        for item in items {
            errors.extend(check_relation(item));
        }
    }
    errors
}

#[rustfmt::skip]
pub fn check_files(metadata: Option<&Value>) -> Vec<Violation> {
    let Some(doc) = metadata else { return Vec::new(); };
    let mut errors = Vec::new();
    if !suffix_free(read(doc, &["name"]), &[".tar", ".gz", ".tgz", ".zip", ".xz", ".bz2", ".zst", ".7z"]) {
        errors.push(Violation::new("file.archive", "name must not end with: .tar, .gz, .tgz, .zip, .xz, .bz2, .zst, .7z. Keep archive bytes in the workspace store's evidence folder and cite the file name and SHA-256. See docs/Documentation.md#metadata-and-links."));
    }
    if !at_most(read(doc, &["bytes"]), 102400) {
        errors.push(Violation::new("file.size", "bytes must be a whole number no greater than 102400. Keep larger bytes in the workspace store's evidence folder and cite the file name and SHA-256. See docs/Documentation.md#metadata-and-links."));
    }
    if let Some(items) = read(doc, &["relations"]).as_array() {
        for item in items {
            errors.extend(check_relation(item));
        }
    }
    errors
}

#[rustfmt::skip]
pub fn check_relation(doc: &Value) -> Vec<Violation> {
    let mut errors = Vec::new();
    if !known_keys(read(doc, &[]), &["kind", "target", "scope", "revision"]) {
        errors.push(Violation::new("relation.fields", "Metadata must be a mapping using only: kind, target, scope, revision. Declare one typed relation with its target and scope. See docs/Documentation.md#metadata-and-links."));
    }
    if !choice(read(doc, &["kind"]), &["depends_on", "refines", "supersedes", "supports"]) {
        errors.push(Violation::new("relation.kind", "kind must be one of: depends_on, refines, supersedes, supports. Use a declared forward relation; inverse relations are derived. See docs/Documentation.md#metadata-and-links."));
    }
    if !nonempty_text(read(doc, &["target"])) {
        errors.push(Violation::new("relation.target", "target must contain nonblank text. Link the target with a relative Markdown link. See docs/Documentation.md#metadata-and-links."));
    }
    if !nonempty_text(read(doc, &["scope"])) {
        errors.push(Violation::new("relation.scope", "scope must contain nonblank text. Name the context in which this claim applies. See docs/Documentation.md#metadata-and-links."));
    }
    if !(read(doc, &["revision"]).is_null() || nonempty_text(read(doc, &["revision"]))) {
        errors.push(Violation::new("relation.revision", "revision may be absent or null; otherwise it must contain nonblank text. Retain an explicit target revision when the claim names one. See docs/Documentation.md#metadata-and-links."));
    }
    errors
}

pub const RULES: &str = "Metadata is optional for ordinary documents; the ADR profile requires it and adds decision rules.\nThese predicates are rendered from the same Lean rules used to generate the Rust checker.\n\n## metadata\n\nFrontmatter is optional.\n\n| Rule | Applies when metadata is present | Required action |\n|---|---|---|\n| `document.mapping` | always | Metadata must be a YAML mapping. Use named YAML properties when metadata is present. See docs/Documentation.md#metadata-and-links. |\n| `relation.list` | always | relations may be absent or null; otherwise it must be a YAML list. Put document relations in YAML list items; absent or null declares none. See docs/Documentation.md#metadata-and-links. |\n\n## adr\n\nMetadata must be a YAML mapping. Start an ADR with --- followed by YAML metadata and a closing ---. See docs/Documentation.md#metadata-and-links.\n\n| Rule | Applies when metadata is present | Required action |\n|---|---|---|\n| `document.mapping` | always | Metadata must be a YAML mapping. Use named YAML properties when metadata is present. See docs/Documentation.md#metadata-and-links. |\n| `relation.list` | always | relations may be absent or null; otherwise it must be a YAML list. Put document relations in YAML list items; absent or null declares none. See docs/Documentation.md#metadata-and-links. |\n| `adr.status` | always | status must be one of: proposed, accepted, rejected, superseded. Choose the decision's actual review state. See docs/Documentation.md#metadata-and-links. |\n| `adr.sources` | always | sources must be a list of nonblank strings. Write source references as YAML list items. See docs/Documentation.md#metadata-and-links. |\n| `adr.date` | status = accepted | decided_on must contain nonblank text. Record the decision date as a quoted string. See docs/Documentation.md#metadata-and-links. |\n| `adr.accepted-sources` | status = accepted | sources must be a nonempty list of nonblank strings. Link the discussion or evidence supporting this accepted decision. See docs/Documentation.md#metadata-and-links. |\n\n## files\n\nEvery file in a checked directory is described by its name and its size in bytes.\n\n| Rule | Applies to a file | Required action |\n|---|---|---|\n| `file.archive` | always | name must not end with: .tar, .gz, .tgz, .zip, .xz, .bz2, .zst, .7z. Keep archive bytes in the workspace store's evidence folder and cite the file name and SHA-256. See docs/Documentation.md#metadata-and-links. |\n| `file.size` | always | bytes must be a whole number no greater than 102400. Keep larger bytes in the workspace store's evidence folder and cite the file name and SHA-256. See docs/Documentation.md#metadata-and-links. |\n\nDates are checked as text; calendar validity and source truth require separate review.\nThe checker does not grant runtime adoption authority.\n\n## Relations\n\n| Forward relation | Derived inverse | Transitive | Acyclic | Meaning |\n|---|---|---|---|---|\n| `depends_on` | `required_by` | true | true | The source requires the target within the stated scope. |\n| `refines` | `refined_by` | true | true | The source specializes the target within the stated scope. |\n| `supersedes` | `superseded_by` | true | true | The source replaces the target within the stated scope; this declaration does not adopt policy. |\n| `supports` | `supported_by` | false | false | The source provides evidence for the target within the stated scope; support is not transitive. |\n\nComposition requires the same scope and matching endpoints, including fragments and revisions.\n\n| Rule | Applies to a declaration | Required action |\n|---|---|---|\n| `relation.fields` | always | Metadata must be a mapping using only: kind, target, scope, revision. Declare one typed relation with its target and scope. See docs/Documentation.md#metadata-and-links. |\n| `relation.kind` | always | kind must be one of: depends_on, refines, supersedes, supports. Use a declared forward relation; inverse relations are derived. See docs/Documentation.md#metadata-and-links. |\n| `relation.target` | always | target must contain nonblank text. Link the target with a relative Markdown link. See docs/Documentation.md#metadata-and-links. |\n| `relation.scope` | always | scope must contain nonblank text. Name the context in which this claim applies. See docs/Documentation.md#metadata-and-links. |\n| `relation.revision` | always | revision may be absent or null; otherwise it must contain nonblank text. Retain an explicit target revision when the claim names one. See docs/Documentation.md#metadata-and-links. |\n";

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn source_allowed(rust: bool, formal: bool, install_shell: bool, svelte: bool) -> bool {
    ((rust || formal) || install_shell) || svelte
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn workflow_allowed(has_run: bool, direct_cargo: bool, shell_override: bool) -> bool {
    !shell_override && (!has_run || direct_cargo)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn source_within(found: u64, base: u64, head: u64) -> bool {
    (found <= base) && (found <= head)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn inventory_accepts(found: u64, listed: u64, previous: u64) -> bool {
    (found == listed) && (listed <= previous)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn publish_mutation(requested: bool, fresh: bool) -> bool {
    requested && fresh
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn mutation_failed(invalid: bool, unlisted: bool, stale: bool, incomplete: bool, empty: bool, errors: bool) -> bool {
    ((((invalid || unlisted) || stale) || incomplete) || empty) || errors
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn mutation_succeeded(runner_ok: bool, fresh: bool, applied: bool, released: bool) -> bool {
    ((runner_ok && fresh) && applied) && released
}

/// The daily test review reads clear only when the change since the reviewed commit was
/// observed and no changed test file is left unreviewed.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn test_review_clear(observed: bool, unreviewed: u64) -> bool {
    observed && (unreviewed == 0)
}

/// The reviewed commit moves only through an explicit review of an observed range that states
/// its reason.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn test_review_advances(observed: bool, reasoned: bool) -> bool {
    observed && reasoned
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn length_accepts(lines: u64, record: Option<u64>) -> bool {
    match record {
        None => lines <= 500,
        Some(n) => (lines <= 500) || (lines <= n),
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn occurrences(line: &str, lines: &[String]) -> u64 {
    lines.iter().filter(|&x| (*x == *line)).cloned().collect::<Vec<_>>().len() as u64
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn comments_accept(lines: &[String], record: &[String]) -> bool {
    lines.iter().all(|line| (occurrences(line, lines) <= occurrences(line, record)))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn comment_directives() -> Vec<String> {
    vec!["@ts-expect-error".to_owned(), "@ts-ignore".to_owned(), "@ts-nocheck".to_owned(), "@ts-check".to_owned(), "oxlint-disable".to_owned(), "oxlint-enable".to_owned(), "eslint-disable".to_owned(), "eslint-enable".to_owned(), "svelte-ignore".to_owned(), "@vite-ignore".to_owned(), "<reference".to_owned()]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    DependsOn,
    Refines,
    Supersedes,
    Supports,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn vocabulary() -> Vec<Kind> {
    vec![Kind::DependsOn, Kind::Refines, Kind::Supersedes, Kind::Supports]
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn kind_name(x: Kind) -> String {
    match x {
        Kind::DependsOn => "depends_on".to_owned(),
        Kind::Refines => "refines".to_owned(),
        Kind::Supersedes => "supersedes".to_owned(),
        Kind::Supports => "supports".to_owned(),
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn kind_inverse(x: Kind) -> String {
    match x {
        Kind::DependsOn => "required_by".to_owned(),
        Kind::Refines => "refined_by".to_owned(),
        Kind::Supersedes => "superseded_by".to_owned(),
        Kind::Supports => "supported_by".to_owned(),
    }
}

/// Support is evidence for one claim, so it neither chains nor forbids a cycle.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn kind_transitive(kind: Kind) -> bool {
    !(kind == Kind::Supports)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn kind_acyclic(kind: Kind) -> bool {
    !(kind == Kind::Supports)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn policy(kind: &str) -> Option<Kind> {
    (&vocabulary()).iter().find(|&&x| (*(&kind_name(x)) == *kind)).cloned()
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn transitive(kind: &str) -> bool {
    match policy(kind) {
        Some(known) => kind_transitive(known),
        None => false,
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn acyclic(kind: &str) -> bool {
    match policy(kind) {
        Some(known) => kind_acyclic(known),
        None => false,
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Kind {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "DependsOn" => Self::DependsOn,
            "Refines" => Self::Refines,
            "Supersedes" => Self::Supersedes,
            "Supports" => Self::Supports,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::DependsOn => serde_json::json!(["DependsOn"]),
            Self::Refines => serde_json::json!(["Refines"]),
            Self::Supersedes => serde_json::json!(["Supersedes"]),
            Self::Supports => serde_json::json!(["Supports"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "source_allowed" => source_allowed(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "workflow_allowed" => workflow_allowed(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "source_within" => source_within(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "inventory_accepts" => inventory_accepts(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "publish_mutation" => publish_mutation(Case::read(&args[0]), Case::read(&args[1])).show(),
        "mutation_failed" => mutation_failed(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5])).show(),
        "mutation_succeeded" => mutation_succeeded(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "test_review_clear" => test_review_clear(Case::read(&args[0]), Case::read(&args[1])).show(),
        "test_review_advances" => test_review_advances(Case::read(&args[0]), Case::read(&args[1])).show(),
        "length_accepts" => length_accepts(Case::read(&args[0]), Case::read(&args[1])).show(),
        "occurrences" => occurrences(&<String>::read(&args[0]), &<Vec<String>>::read(&args[1])).show(),
        "comments_accept" => comments_accept(&<Vec<String>>::read(&args[0]), &<Vec<String>>::read(&args[1])).show(),
        "comment_directives" => comment_directives().show(),
        "vocabulary" => vocabulary().show(),
        "kind_name" => kind_name(Case::read(&args[0])).show(),
        "kind_inverse" => kind_inverse(Case::read(&args[0])).show(),
        "kind_transitive" => kind_transitive(Case::read(&args[0])).show(),
        "kind_acyclic" => kind_acyclic(Case::read(&args[0])).show(),
        "policy" => policy(&<String>::read(&args[0])).show(),
        "transitive" => transitive(&<String>::read(&args[0])).show(),
        "acyclic" => acyclic(&<String>::read(&args[0])).show(),
        _ => return None,
    })
}
