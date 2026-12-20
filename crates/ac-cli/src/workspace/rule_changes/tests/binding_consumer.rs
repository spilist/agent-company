use serde_json::json;
use std::fs;

use super::super::{git, inputs, render::render_changes};

#[test]
fn a_direct_generated_rule_consumer_needs_no_change_through_install_evidence() {
    let before = json!([[
        "generated-output::promise::consumer_promises",
        [["promise_generated::promise_allowed(is_human, same_thread, true)"]]
    ]]);
    let after = json!([[
        "generated-output::promise::consumer_promises",
        [["promise_generated::promise_allowed(is_human, true, true)"]]
    ]]);
    assert!(
        render_changes(&before, &after)
            .unwrap_err()
            .to_string()
            .contains("changed without a changed sampled rule for promise")
    );
}

#[test]
fn a_docs_profile_change_cannot_mask_an_unrelated_emitter_change() {
    let before = json!([
        [
            "generated-output::docs::manual_profile_files",
            [["if !suffix(x) {}\nif !at_most(x, 102400) { \"no greater than 102400\" }"]]
        ],
        [
            "docs-manual::profile_source_files",
            [[{"limit": 102400, "message": "no greater than 102400"}]]
        ]
    ]);
    let valid = json!([
        [
            "generated-output::docs::manual_profile_files",
            [["if !suffix(x) {}\nif !at_most(x, 102401) { \"no greater than 102401\" }"]]
        ],
        [
            "docs-manual::profile_source_files",
            [[{"limit": 102401, "message": "no greater than 102401"}]]
        ]
    ]);
    assert!(render_changes(&before, &valid).unwrap().is_some());
    let masked = json!([
        [
            "generated-output::docs::manual_profile_files",
            [["if suffix(x) {}\nif !at_most(x, 102401) { \"no greater than 102401\" }"]]
        ],
        [
            "docs-manual::profile_source_files",
            [[{"limit": 102401, "message": "no greater than 102401"}]]
        ]
    ]);
    assert!(
        render_changes(&before, &masked)
            .unwrap_err()
            .to_string()
            .contains("changes outside its sampled rule values")
    );
}

#[test]
fn a_duty_range_change_cannot_emit_a_different_range() {
    let before = json!([
        [
            "generated-output::duty::manual_hidden",
            [["fn hidden(character: char) -> bool { matches!(character as u32, 66..=66) }\n"]]
        ],
        ["duty::hidden_ranges", [[66, 66]]]
    ]);
    let valid = json!([
        [
            "generated-output::duty::manual_hidden",
            [["fn hidden(character: char) -> bool { matches!(character as u32, 66..=68) }\n"]]
        ],
        ["duty::hidden_ranges", [[66, 68]]]
    ]);
    assert!(render_changes(&before, &valid).unwrap().is_some());
    let masked = json!([
        [
            "generated-output::duty::manual_hidden",
            [["fn hidden(character: char) -> bool { matches!(character as u32, 66..=67) }\n"]]
        ],
        ["duty::hidden_ranges", [[66, 68]]]
    ]);
    assert!(
        render_changes(&before, &masked)
            .unwrap_err()
            .to_string()
            .contains("does not match its sampled ranges")
    );
    let first_arm = json!([
        [
            "generated-output::duty::manual_hidden",
            [[
                "fn hidden(character: char) -> bool { matches!(character as u32, 66..=66 | 66..=67) }\n"
            ]]
        ],
        ["duty::hidden_ranges", [[66, 67]]]
    ]);
    assert!(
        render_changes(&before, &first_arm)
            .unwrap_err()
            .to_string()
            .contains("does not match its sampled ranges")
    );
    let single = json!([
        [
            "generated-output::duty::manual_hidden",
            [["fn hidden(character: char) -> bool { matches!(character as u32, 66) }\n"]]
        ],
        ["duty::hidden_ranges", [[66, 68]]]
    ]);
    assert!(
        render_changes(&before, &single)
            .unwrap_err()
            .to_string()
            .contains("unsampled pattern")
    );
    let negated = json!([
        [
            "generated-output::duty::manual_hidden",
            [["fn hidden(character: char) -> bool { !matches!(character as u32, 66..=66) }\n"]]
        ],
        ["duty::hidden_ranges", [[66, 68]]]
    ]);
    let error = render_changes(&before, &negated).unwrap_err().to_string();
    assert!(error.contains("unsampled pattern"), "{error}");
}

#[test]
fn every_changed_direct_generated_consumer_selects_comparison_evidence() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "--quiet"]).unwrap();
    git(&repo, &["config", "user.name", "Rule check"]).unwrap();
    git(&repo, &["config", "user.email", "rule-check"]).unwrap();
    let generated = repo.join("crates/ac-cli/src/slots/generated.rs");
    let origin = repo.join("crates/ac-cli/src/slots/mod.rs");
    let consumer = repo.join("crates/ac-cli/src/slots/use_rule.rs");
    let unrelated = repo.join("crates/ac-cli/src/main.rs");
    fs::create_dir_all(consumer.parent().unwrap()).unwrap();
    fs::write(
        &generated,
        "pub fn valid_count(count: usize) -> bool { count > 0 }\n",
    )
    .unwrap();
    fs::write(&origin, "pub(crate) use generated::{valid_count};\n").unwrap();
    fs::write(&unrelated, "fn main() { valid_count(1); }\n").unwrap();
    fs::create_dir_all(consumer.parent().unwrap()).unwrap();
    fs::write(
        &consumer,
        "use crate::slots::valid_count;\nfn count() -> bool { valid_count(1) }\n",
    )
    .unwrap();
    fs::write(&unrelated, "fn main() { valid_count(1) && true; }\n").unwrap();
    git(&repo, &["add", "."]).unwrap();
    git(&repo, &["commit", "--quiet", "-m", "Base"]).unwrap();
    fs::write(
        &consumer,
        "use crate::slots::valid_count;\nfn count() -> bool { valid_count(1) && true }\n",
    )
    .unwrap();
    git(
        &repo,
        &["commit", "--quiet", "-am", "Bypass one generated rule"],
    )
    .unwrap();
    let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
    let found = inputs(&[format!("Install {}", head.trim())], &repo)
        .unwrap()
        .unwrap();
    assert_eq!(
        found.consumer_paths(),
        vec!["crates/ac-cli/src/slots/use_rule.rs"]
    );
    assert_eq!(found.specs.unwrap()[0].executable, "journalspec");
}

#[test]
fn a_super_reexport_consumer_needs_only_its_own_import() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "--quiet"]).unwrap();
    git(&repo, &["config", "user.name", "Rule check"]).unwrap();
    git(&repo, &["config", "user.email", "rule-check"]).unwrap();
    let generated = repo.join("crates/ac-cli/src/slots/generated.rs");
    let reexport = repo.join("crates/ac-cli/src/docs/mod.rs");
    let consumer = repo.join("crates/ac-cli/src/docs/styles.rs");
    let unrelated = repo.join("crates/ac-cli/src/main.rs");
    fs::create_dir_all(consumer.parent().unwrap()).unwrap();
    fs::create_dir_all(generated.parent().unwrap()).unwrap();
    fs::write(
        &generated,
        "pub fn valid_count(count: usize) -> bool { count > 0 }\n",
    )
    .unwrap();
    fs::write(
        &reexport,
        "pub(crate) use generated::{valid_count};\npub fn run() {}\n",
    )
    .unwrap();
    fs::write(&consumer, "fn count() -> bool { super::valid_count(1) }\n").unwrap();
    fs::write(
        &unrelated,
        "fn main() { let _ = docs::run(); valid_count(1); }\n",
    )
    .unwrap();
    git(&repo, &["add", "."]).unwrap();
    git(&repo, &["commit", "--quiet", "-m", "Base"]).unwrap();
    fs::write(
        &consumer,
        "fn count() -> bool { super::valid_count(1) && true }\n",
    )
    .unwrap();
    fs::write(
        &unrelated,
        "fn main() { let _ = docs::run(); valid_count(1) && true; }\n",
    )
    .unwrap();
    git(
        &repo,
        &[
            "commit",
            "--quiet",
            "-am",
            "Change one consumer and an unrelated name",
        ],
    )
    .unwrap();
    let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
    let found = inputs(&[format!("Install {}", head.trim())], &repo)
        .unwrap()
        .unwrap();
    assert_eq!(
        found.consumer_paths(),
        vec!["crates/ac-cli/src/docs/styles.rs"]
    );
}

#[test]
fn a_grouped_reexport_import_selects_the_changed_consumer() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "--quiet"]).unwrap();
    git(&repo, &["config", "user.name", "Rule check"]).unwrap();
    git(&repo, &["config", "user.email", "rule-check"]).unwrap();
    let generated = repo.join("crates/ac-cli/src/slots/generated.rs");
    let reexport = repo.join("crates/ac-cli/src/docs/mod.rs");
    let consumer = repo.join("crates/ac-cli/src/slots/use_rule.rs");
    let unrelated = repo.join("crates/ac-cli/src/main.rs");
    fs::create_dir_all(consumer.parent().unwrap()).unwrap();
    fs::create_dir_all(reexport.parent().unwrap()).unwrap();
    fs::write(
        &generated,
        "pub fn valid_count(count: usize) -> bool { count > 0 }\n",
    )
    .unwrap();
    fs::write(
        &reexport,
        "pub(crate) use generated::{valid_count};\npub fn run() {}\n",
    )
    .unwrap();
    fs::write(
        &consumer,
        "use crate::docs::{other, valid_count};\nfn count() -> bool { valid_count(1) }\n",
    )
    .unwrap();
    fs::write(
        &unrelated,
        "fn main() { let _ = docs::run(); valid_count(1); }\n",
    )
    .unwrap();
    git(&repo, &["add", "."]).unwrap();
    git(&repo, &["commit", "--quiet", "-m", "Base"]).unwrap();
    fs::write(
        &consumer,
        "use crate::docs::{other, valid_count};\nfn count() -> bool { valid_count(1) && true }\n",
    )
    .unwrap();
    fs::write(
        &unrelated,
        "fn main() { let _ = docs::run(); valid_count(1) && true; }\n",
    )
    .unwrap();
    git(
        &repo,
        &[
            "commit",
            "--quiet",
            "-am",
            "Change one grouped consumer and an unrelated name",
        ],
    )
    .unwrap();
    let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
    let found = inputs(&[format!("Install {}", head.trim())], &repo)
        .unwrap()
        .unwrap();
    assert_eq!(
        found.consumer_paths(),
        vec!["crates/ac-cli/src/slots/use_rule.rs"]
    );
}

#[test]
fn a_grouped_module_alias_selects_the_changed_consumer() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "--quiet"]).unwrap();
    git(&repo, &["config", "user.name", "Rule check"]).unwrap();
    git(&repo, &["config", "user.email", "rule-check"]).unwrap();
    let generated = repo.join("crates/ac-cli/src/slots/generated.rs");
    let reexport = repo.join("crates/ac-cli/src/docs/mod.rs");
    let consumer = repo.join("crates/ac-cli/src/slots/use_rule.rs");
    fs::create_dir_all(consumer.parent().unwrap()).unwrap();
    fs::create_dir_all(reexport.parent().unwrap()).unwrap();
    fs::write(
        &generated,
        "pub fn valid_count(count: usize) -> bool { count > 0 }\n",
    )
    .unwrap();
    fs::write(
        &reexport,
        "pub(crate) use generated::{valid_count};\npub fn run() {}\n",
    )
    .unwrap();
    fs::write(
        &consumer,
        "use crate::docs::{self as policy};\nfn count() -> bool { policy::valid_count(1) }\n",
    )
    .unwrap();
    git(&repo, &["add", "."]).unwrap();
    git(&repo, &["commit", "--quiet", "-m", "Base"]).unwrap();
    fs::write(
        &consumer,
        "use crate::docs::{self as policy};\nfn count() -> bool { policy::valid_count(1) && true }\n",
    )
    .unwrap();
    git(
        &repo,
        &[
            "commit",
            "--quiet",
            "-am",
            "Change one grouped module alias consumer",
        ],
    )
    .unwrap();
    let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
    let found = inputs(&[format!("Install {}", head.trim())], &repo)
        .unwrap()
        .unwrap();
    assert_eq!(
        found.consumer_paths(),
        vec!["crates/ac-cli/src/slots/use_rule.rs"]
    );
}

#[test]
fn a_reexported_generated_module_selects_its_nested_consumer() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "--quiet"]).unwrap();
    git(&repo, &["config", "user.name", "Rule check"]).unwrap();
    git(&repo, &["config", "user.email", "rule-check"]).unwrap();
    let generated = repo.join("crates/ac-cli/src/workspace/source_inventory/generated.rs");
    let reexport = repo.join("crates/ac-cli/src/workspace/mod.rs");
    let consumer = repo.join("crates/ac-cli/src/workspace/delivery/mention.rs");
    fs::create_dir_all(generated.parent().unwrap()).unwrap();
    fs::create_dir_all(consumer.parent().unwrap()).unwrap();
    fs::write(
        &generated,
        "pub fn valid_count(count: usize) -> bool { count > 0 }\n",
    )
    .unwrap();
    fs::write(
        &reexport,
        "pub(crate) use source_inventory::{other, generated as origin};\n",
    )
    .unwrap();
    fs::write(
        &consumer,
        "use crate::workspace::origin;\nfn count() -> bool { origin::valid_count(1) }\n",
    )
    .unwrap();
    git(&repo, &["add", "."]).unwrap();
    git(&repo, &["commit", "--quiet", "-m", "Base"]).unwrap();
    fs::write(
        &consumer,
        "use crate::workspace::origin;\nfn count() -> bool { origin::valid_count(1) && true }\n",
    )
    .unwrap();
    git(
        &repo,
        &[
            "commit",
            "--quiet",
            "-am",
            "Change one nested generated-module consumer",
        ],
    )
    .unwrap();
    let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
    let found = inputs(&[format!("Install {}", head.trim())], &repo)
        .unwrap()
        .unwrap();
    assert_eq!(
        found.consumer_paths(),
        vec!["crates/ac-cli/src/workspace/delivery/mention.rs"]
    );
}

#[test]
fn a_glob_import_does_not_select_a_file_that_never_uses_the_generated_export() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "--quiet"]).unwrap();
    git(&repo, &["config", "user.name", "Rule check"]).unwrap();
    git(&repo, &["config", "user.email", "rule-check"]).unwrap();
    let generated = repo.join("crates/ac-cli/src/workspace/source_inventory/generated.rs");
    let reexport = repo.join("crates/ac-cli/src/workspace/mod.rs");
    let unrelated = repo.join("crates/ac-cli/src/workspace/ask.rs");
    fs::create_dir_all(generated.parent().unwrap()).unwrap();
    fs::write(
        &generated,
        "pub fn valid_count(count: usize) -> bool { count > 0 }\npub fn thread() {}\npub fn Thread() {}\n",
    )
    .unwrap();
    fs::write(
        &reexport,
        "pub(crate) use source_inventory::{valid_count, generated as origin};\n",
    )
    .unwrap();
    fs::write(
        &unrelated,
        "use super::*;\nfn ask() { thread(); Thread(); eprintln!(\"Give --about only once\"); }\n",
    )
    .unwrap();
    git(&repo, &["add", "."]).unwrap();
    git(&repo, &["commit", "--quiet", "-m", "Base"]).unwrap();
    fs::write(
        &unrelated,
        "use super::*;\nfn ask() { thread(); Thread(); eprintln!(\"Give the option only once\"); }\n",
    )
    .unwrap();
    git(
        &repo,
        &["commit", "--quiet", "-am", "Change an unrelated diagnostic"],
    )
    .unwrap();
    let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
    let found = inputs(&[format!("Install {}", head.trim())], &repo)
        .unwrap()
        .unwrap();
    assert!(found.consumers.is_empty(), "{:?}", found.consumers);
}
