// Generated from docs/spec/Rules.lean, Relations.lean and Emit.lean.
use super::relations::RelationEdge;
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

#[rustfmt::skip]
pub fn relation_policy(kind: &str) -> Option<(&'static str, bool, bool)> {
    match kind {
        "depends_on" => Some(("required_by", true, true)),
        "refines" => Some(("refined_by", true, true)),
        "supersedes" => Some(("superseded_by", true, true)),
        "supports" => Some(("supported_by", false, false)),
        _ => None,
    }
}

pub fn composable(left: &RelationEdge, right: &RelationEdge) -> bool {
    left.target == right.source
        && left.kind == right.kind
        && left.scope == right.scope
        && relation_policy(&left.kind).is_some_and(|(_, transitive, _)| transitive)
}

pub fn forbidden_cycle(edge: &RelationEdge) -> bool {
    edge.source == edge.target && relation_policy(&edge.kind).is_some_and(|(_, _, acyclic)| acyclic)
}

#[rustfmt::skip]
pub fn length_accepts(lines: usize, record: Option<usize>) -> bool {
    match record { None => lines <= 500, Some(n) => lines > 500 && lines == n }
}

pub const RULES: &str = "Metadata is optional for ordinary documents; the ADR profile requires it and adds decision rules.\nThese predicates are rendered from the same Lean rules used to generate the Rust checker.\n\n## metadata\n\nFrontmatter is optional.\n\n| Rule | Applies when metadata is present | Required action |\n|---|---|---|\n| `document.mapping` | always | Metadata must be a YAML mapping. Use named YAML properties when metadata is present. See docs/Documentation.md#metadata-and-links. |\n| `relation.list` | always | relations may be absent or null; otherwise it must be a YAML list. Put document relations in YAML list items; absent or null declares none. See docs/Documentation.md#metadata-and-links. |\n\n## adr\n\nMetadata must be a YAML mapping. Start an ADR with --- followed by YAML metadata and a closing ---. See docs/Documentation.md#metadata-and-links.\n\n| Rule | Applies when metadata is present | Required action |\n|---|---|---|\n| `document.mapping` | always | Metadata must be a YAML mapping. Use named YAML properties when metadata is present. See docs/Documentation.md#metadata-and-links. |\n| `relation.list` | always | relations may be absent or null; otherwise it must be a YAML list. Put document relations in YAML list items; absent or null declares none. See docs/Documentation.md#metadata-and-links. |\n| `adr.status` | always | status must be one of: proposed, accepted, rejected, superseded. Choose the decision's actual review state. See docs/Documentation.md#metadata-and-links. |\n| `adr.sources` | always | sources must be a list of nonblank strings. Write source references as YAML list items. See docs/Documentation.md#metadata-and-links. |\n| `adr.date` | status = accepted | decided_on must contain nonblank text. Record the decision date as a quoted string. See docs/Documentation.md#metadata-and-links. |\n| `adr.accepted-sources` | status = accepted | sources must be a nonempty list of nonblank strings. Link the discussion or evidence supporting this accepted decision. See docs/Documentation.md#metadata-and-links. |\n\n## files\n\nEvery file in a checked directory is described by its name and its size in bytes.\n\n| Rule | Applies to a file | Required action |\n|---|---|---|\n| `file.archive` | always | name must not end with: .tar, .gz, .tgz, .zip, .xz, .bz2, .zst, .7z. Keep archive bytes in the workspace store's evidence folder and cite the file name and SHA-256. See docs/Documentation.md#metadata-and-links. |\n| `file.size` | always | bytes must be a whole number no greater than 102400. Keep larger bytes in the workspace store's evidence folder and cite the file name and SHA-256. See docs/Documentation.md#metadata-and-links. |\n\nDates are checked as text; calendar validity and source truth require separate review.\nThe checker does not grant runtime adoption authority.\n\n## Relations\n\n| Forward relation | Derived inverse | Transitive | Acyclic | Meaning |\n|---|---|---|---|---|\n| `depends_on` | `required_by` | true | true | The source requires the target within the stated scope. |\n| `refines` | `refined_by` | true | true | The source specializes the target within the stated scope. |\n| `supersedes` | `superseded_by` | true | true | The source replaces the target within the stated scope; this declaration does not adopt policy. |\n| `supports` | `supported_by` | false | false | The source provides evidence for the target within the stated scope; support is not transitive. |\n\nComposition requires the same scope and matching endpoints, including fragments and revisions.\n\n| Rule | Applies to a declaration | Required action |\n|---|---|---|\n| `relation.fields` | always | Metadata must be a mapping using only: kind, target, scope, revision. Declare one typed relation with its target and scope. See docs/Documentation.md#metadata-and-links. |\n| `relation.kind` | always | kind must be one of: depends_on, refines, supersedes, supports. Use a declared forward relation; inverse relations are derived. See docs/Documentation.md#metadata-and-links. |\n| `relation.target` | always | target must contain nonblank text. Link the target with a relative Markdown link. See docs/Documentation.md#metadata-and-links. |\n| `relation.scope` | always | scope must contain nonblank text. Name the context in which this claim applies. See docs/Documentation.md#metadata-and-links. |\n| `relation.revision` | always | revision may be absent or null; otherwise it must contain nonblank text. Retain an explicit target revision when the claim names one. See docs/Documentation.md#metadata-and-links. |\n";
