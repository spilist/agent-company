use std::fs;

use super::super::{git, inputs};

#[test]
fn a_nested_group_import_selects_its_reexport_consumer() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "--quiet"]).unwrap();
    git(&repo, &["config", "user.name", "Rule check"]).unwrap();
    git(&repo, &["config", "user.email", "rule-check"]).unwrap();
    let generated = repo.join("crates/ac-cli/src/docs/generated.rs");
    let reexport = repo.join("crates/ac-cli/src/docs/mod.rs");
    let consumer = repo.join("crates/ac-cli/src/mutation/mod.rs");
    fs::create_dir_all(generated.parent().unwrap()).unwrap();
    fs::create_dir_all(consumer.parent().unwrap()).unwrap();
    fs::write(
        &generated,
        "pub fn test_review_clear(ok: bool, count: u64) -> bool { ok && count > 0 }\n",
    )
    .unwrap();
    fs::write(
        &reexport,
        "pub(crate) use generated::{test_review_clear};\n",
    )
    .unwrap();
    fs::write(
        &consumer,
        "use crate::{mutation::{items::Item}, docs::{test_review_clear}};\nfn verdict(ok: bool, n: u64) -> bool { n > 0 }\n",
    )
    .unwrap();
    git(&repo, &["add", "."]).unwrap();
    git(&repo, &["commit", "--quiet", "-m", "Base"]).unwrap();
    fs::write(
        &consumer,
        "use crate::{mutation::{items::Item}, docs::{test_review_clear}};\nfn verdict(ok: bool, n: u64) -> bool { test_review_clear(ok, n) }\n",
    )
    .unwrap();
    git(
        &repo,
        &["commit", "--quiet", "-am", "Use the generated verdict rule"],
    )
    .unwrap();
    let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
    let found = inputs(&[format!("Install {}", head.trim())], &repo)
        .unwrap()
        .unwrap();
    assert_eq!(
        found.consumer_paths(),
        vec!["crates/ac-cli/src/mutation/mod.rs"]
    );
}

#[test]
fn a_grouped_import_through_a_module_alias_selects_the_consumer() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "--quiet"]).unwrap();
    git(&repo, &["config", "user.name", "Rule check"]).unwrap();
    git(&repo, &["config", "user.email", "rule-check"]).unwrap();
    let generated = repo.join("crates/ac-cli/src/docs/generated.rs");
    let reexport = repo.join("crates/ac-cli/src/docs/mod.rs");
    let consumer = repo.join("crates/ac-cli/src/mutation/mod.rs");
    fs::create_dir_all(generated.parent().unwrap()).unwrap();
    fs::create_dir_all(consumer.parent().unwrap()).unwrap();
    fs::write(
        &generated,
        "pub fn test_review_clear(ok: bool, count: u64) -> bool { ok && count > 0 }\n",
    )
    .unwrap();
    fs::write(
        &reexport,
        "pub(crate) use generated::{test_review_clear};\n",
    )
    .unwrap();
    fs::write(
        &consumer,
        "use crate::docs as policy;\nuse policy as checks;\nfn verdict(ok: bool) -> bool { ok }\n",
    )
    .unwrap();
    git(&repo, &["add", "."]).unwrap();
    git(&repo, &["commit", "--quiet", "-m", "Base"]).unwrap();
    fs::write(
        &consumer,
        "use crate::docs as policy;\nuse policy as checks;\nfn verdict(ok: bool) -> bool { checks::test_review_clear(ok, 1) }\n",
    )
    .unwrap();
    git(
        &repo,
        &[
            "commit",
            "--quiet",
            "-am",
            "Use a generated rule through a local alias",
        ],
    )
    .unwrap();
    let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
    let found = inputs(&[format!("Install {}", head.trim())], &repo)
        .unwrap()
        .unwrap();
    assert_eq!(
        found.consumer_paths(),
        vec!["crates/ac-cli/src/mutation/mod.rs"]
    );
}

#[test]
fn a_self_qualified_grouped_import_through_a_module_alias_selects_the_consumer() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "--quiet"]).unwrap();
    git(&repo, &["config", "user.name", "Rule check"]).unwrap();
    git(&repo, &["config", "user.email", "rule-check"]).unwrap();
    let generated = repo.join("crates/ac-cli/src/docs/generated.rs");
    let reexport = repo.join("crates/ac-cli/src/docs/mod.rs");
    let consumer = repo.join("crates/ac-cli/src/mutation/mod.rs");
    fs::create_dir_all(generated.parent().unwrap()).unwrap();
    fs::create_dir_all(consumer.parent().unwrap()).unwrap();
    fs::write(
        &generated,
        "pub fn test_review_clear(ok: bool, count: u64) -> bool { ok && count > 0 }\n",
    )
    .unwrap();
    fs::write(
        &reexport,
        "pub(crate) use generated::{test_review_clear};\n",
    )
    .unwrap();
    fs::write(
        &consumer,
        "use crate::docs as policy;\nuse self::policy::{test_review_clear as clear};\nfn verdict(ok: bool) -> bool { ok }\n",
    )
    .unwrap();
    git(&repo, &["add", "."]).unwrap();
    git(&repo, &["commit", "--quiet", "-m", "Base"]).unwrap();
    fs::write(
        &consumer,
        "use crate::docs as policy;\nuse self::policy::{test_review_clear as clear};\nfn verdict(ok: bool) -> bool { clear(ok, 1) }\n",
    )
    .unwrap();
    git(
        &repo,
        &[
            "commit",
            "--quiet",
            "-am",
            "Use a generated rule through a self-qualified alias",
        ],
    )
    .unwrap();
    let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
    let found = inputs(&[format!("Install {}", head.trim())], &repo)
        .unwrap()
        .unwrap();
    assert_eq!(
        found.consumer_paths(),
        vec!["crates/ac-cli/src/mutation/mod.rs"]
    );
}

#[test]
fn an_ordinary_imported_module_name_selects_its_grouped_consumer() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "--quiet"]).unwrap();
    git(&repo, &["config", "user.name", "Rule check"]).unwrap();
    git(&repo, &["config", "user.email", "rule-check"]).unwrap();
    let generated = repo.join("crates/ac-cli/src/docs/generated.rs");
    let reexport = repo.join("crates/ac-cli/src/docs/mod.rs");
    let consumer = repo.join("crates/ac-cli/src/mutation/mod.rs");
    fs::create_dir_all(generated.parent().unwrap()).unwrap();
    fs::create_dir_all(consumer.parent().unwrap()).unwrap();
    fs::write(
        &generated,
        "pub fn test_review_clear(ok: bool, count: u64) -> bool { ok && count > 0 }\n",
    )
    .unwrap();
    fs::write(
        &reexport,
        "pub(crate) use generated::{test_review_clear};\n",
    )
    .unwrap();
    fs::write(
        &consumer,
        "use crate::docs;\nuse docs::{test_review_clear};\nfn verdict(ok: bool, count: u64) -> bool { test_review_clear(ok, count) }\n",
    )
    .unwrap();
    git(&repo, &["add", "."]).unwrap();
    git(&repo, &["commit", "--quiet", "-m", "Base"]).unwrap();
    fs::write(
        &consumer,
        "use crate::docs;\nuse docs::{test_review_clear};\nfn verdict(ok: bool, count: u64) -> bool { !test_review_clear(ok, count) }\n",
    )
    .unwrap();
    git(
        &repo,
        &["commit", "--quiet", "-am", "Negate a generated rule import"],
    )
    .unwrap();
    let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
    let found = inputs(&[format!("Install {}", head.trim())], &repo)
        .unwrap()
        .unwrap();
    assert_eq!(
        found.consumer_paths(),
        vec!["crates/ac-cli/src/mutation/mod.rs"]
    );
}

#[test]
fn a_parent_glob_import_selects_a_sibling_reexport_consumer() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "--quiet"]).unwrap();
    git(&repo, &["config", "user.name", "Rule check"]).unwrap();
    git(&repo, &["config", "user.email", "rule-check"]).unwrap();
    let generated = repo.join("crates/ac-cli/src/docs/generated.rs");
    let reexport = repo.join("crates/ac-cli/src/workspace/mod.rs");
    let consumer = repo.join("crates/ac-cli/src/workspace/ask_command.rs");
    fs::create_dir_all(generated.parent().unwrap()).unwrap();
    fs::create_dir_all(reexport.parent().unwrap()).unwrap();
    fs::write(
        &generated,
        "pub fn test_review_clear(ok: bool, count: u64) -> bool { ok && count > 0 }\n",
    )
    .unwrap();
    fs::write(
        &reexport,
        "pub(crate) use crate::docs::generated as origin;\n",
    )
    .unwrap();
    fs::write(
        &consumer,
        "use super::*;\nfn verdict(ok: bool, count: u64) -> bool { ok && count > 0 }\n",
    )
    .unwrap();
    git(&repo, &["add", "."]).unwrap();
    git(&repo, &["commit", "--quiet", "-m", "Base"]).unwrap();
    fs::write(
        &consumer,
        "use super::*;\nfn verdict(ok: bool, count: u64) -> bool { origin::test_review_clear(ok, count) }\n",
    )
    .unwrap();
    git(
        &repo,
        &[
            "commit",
            "--quiet",
            "-am",
            "Use a generated rule through a parent glob",
        ],
    )
    .unwrap();
    let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
    let found = inputs(&[format!("Install {}", head.trim())], &repo)
        .unwrap()
        .unwrap();
    assert_eq!(
        found.consumer_paths(),
        vec!["crates/ac-cli/src/workspace/ask_command.rs"]
    );
}

#[test]
fn a_parent_module_alias_selects_a_nested_reexport_consumer() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "--quiet"]).unwrap();
    git(&repo, &["config", "user.name", "Rule check"]).unwrap();
    git(&repo, &["config", "user.email", "rule-check"]).unwrap();
    let generated = repo.join("crates/ac-cli/src/docs/generated.rs");
    let reexport = repo.join("crates/ac-cli/src/workspace/mod.rs");
    let consumer = repo.join("crates/ac-cli/src/workspace/task_sources.rs");
    fs::create_dir_all(generated.parent().unwrap()).unwrap();
    fs::create_dir_all(reexport.parent().unwrap()).unwrap();
    fs::write(
        &generated,
        "pub fn test_review_clear(ok: bool, count: u64) -> bool { ok && count > 0 }\n",
    )
    .unwrap();
    fs::write(
        &reexport,
        "pub(crate) use crate::docs::generated as origin;\n",
    )
    .unwrap();
    fs::write(
        &consumer,
        "use crate::workspace as ws;\nfn verdict(ok: bool, count: u64) -> bool { ok && count > 0 }\n",
    )
    .unwrap();
    git(&repo, &["add", "."]).unwrap();
    git(&repo, &["commit", "--quiet", "-m", "Base"]).unwrap();
    fs::write(
        &consumer,
        "use crate::workspace as ws;\nfn verdict(ok: bool, count: u64) -> bool { ws::origin::test_review_clear(ok, count) }\n",
    )
    .unwrap();
    git(
        &repo,
        &[
            "commit",
            "--quiet",
            "-am",
            "Use a generated rule through a parent module alias",
        ],
    )
    .unwrap();
    let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
    let found = inputs(&[format!("Install {}", head.trim())], &repo)
        .unwrap()
        .unwrap();
    assert_eq!(
        found.consumer_paths(),
        vec!["crates/ac-cli/src/workspace/task_sources.rs"]
    );
}

#[test]
fn a_public_reexport_chain_selects_a_super_path_consumer() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "--quiet"]).unwrap();
    git(&repo, &["config", "user.name", "Rule check"]).unwrap();
    git(&repo, &["config", "user.email", "rule-check"]).unwrap();
    let generated = repo.join("crates/ac-cli/src/workspace/generated.rs");
    let types = repo.join("crates/ac-cli/src/workspace/types.rs");
    let reexport = repo.join("crates/ac-cli/src/workspace/mod.rs");
    let consumer = repo.join("crates/ac-cli/src/workspace/server.rs");
    fs::create_dir_all(generated.parent().unwrap()).unwrap();
    fs::write(
        &generated,
        "pub enum Capability { Work }\npub enum Command { Wip { reason: String } }\n",
    )
    .unwrap();
    fs::write(
        &types,
        "pub use super::generated::{Capability, Command};\npub struct Request;\n",
    )
    .unwrap();
    fs::write(
        &reexport,
        "mod types;\npub use types::{Command, Request};\n",
    )
    .unwrap();
    fs::write(
        &consumer,
        "fn change(command: super::Command) { let _ = command; }\n",
    )
    .unwrap();
    git(&repo, &["add", "."]).unwrap();
    git(&repo, &["commit", "--quiet", "-m", "Base"]).unwrap();
    fs::write(
        &consumer,
        "fn change(command: super::Command) { if let super::Command::Wip { reason } = command { let _ = reason; } }\n",
    )
    .unwrap();
    git(
        &repo,
        &[
            "commit",
            "--quiet",
            "-am",
            "Read the generated command through the parent",
        ],
    )
    .unwrap();
    let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
    let found = inputs(&[format!("Install {}", head.trim())], &repo)
        .unwrap()
        .unwrap();
    assert_eq!(
        found.consumer_paths(),
        vec!["crates/ac-cli/src/workspace/server.rs"]
    );
}

#[test]
fn a_chained_self_qualified_alias_selects_its_generated_consumer() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "--quiet"]).unwrap();
    git(&repo, &["config", "user.name", "Rule check"]).unwrap();
    git(&repo, &["config", "user.email", "rule-check"]).unwrap();
    let generated = repo.join("crates/ac-cli/src/docs/generated.rs");
    let reexport = repo.join("crates/ac-cli/src/docs/mod.rs");
    let consumer = repo.join("crates/ac-cli/src/mutation/mod.rs");
    fs::create_dir_all(generated.parent().unwrap()).unwrap();
    fs::create_dir_all(consumer.parent().unwrap()).unwrap();
    fs::write(
        &generated,
        "pub fn publish_mutation(ok: bool, allowed: bool) -> bool { ok && allowed }\n",
    )
    .unwrap();
    fs::write(&reexport, "pub use generated::publish_mutation;\n").unwrap();
    fs::write(&consumer, "fn verdict() -> bool { false }\n").unwrap();
    git(&repo, &["add", "."]).unwrap();
    git(&repo, &["commit", "--quiet", "-m", "Base"]).unwrap();
    fs::write(
        &consumer,
        "use crate::docs as policy;\nuse self::policy as checks;\nuse checks::{publish_mutation as publish};\nfn verdict(ok: bool, allowed: bool) -> bool { publish(ok, allowed) }\n",
    )
    .unwrap();
    git(
        &repo,
        &[
            "commit",
            "--quiet",
            "-am",
            "Use a twice-aliased generated rule",
        ],
    )
    .unwrap();
    let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
    let found = inputs(&[format!("Install {}", head.trim())], &repo)
        .unwrap()
        .unwrap();
    assert_eq!(
        found.consumer_paths(),
        vec!["crates/ac-cli/src/mutation/mod.rs"]
    );
}

#[test]
fn a_separate_test_crate_module_is_not_a_generated_consumer() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "--quiet"]).unwrap();
    git(&repo, &["config", "user.name", "Rule check"]).unwrap();
    git(&repo, &["config", "user.email", "rule-check"]).unwrap();
    let root = repo.join("crates/ac-cli");
    fs::create_dir_all(root.join("src/workspace")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"fixture\"\nversion = \"0.1.0\"\n[[test]]\nname = \"workspace_command\"\npath = \"src/workspace/command_test.rs\"\n",
    )
    .unwrap();
    fs::write(
        root.join("src/workspace/generated.rs"),
        "pub enum Command { Wip }\n",
    )
    .unwrap();
    fs::write(
        root.join("src/workspace/types.rs"),
        "pub use generated::Command;\n",
    )
    .unwrap();
    fs::write(
        root.join("src/workspace/mod.rs"),
        "mod types;\npub use types::Command;\n",
    )
    .unwrap();
    fs::write(
        root.join("src/workspace/command_test.rs"),
        "use std::process::Command;\nmod reply_command;\n",
    )
    .unwrap();
    fs::write(
        root.join("src/workspace/reply_command.rs"),
        "use super::*;\nfn reply() { Command::new(\"A page reply.\"); }\n",
    )
    .unwrap();
    git(&repo, &["add", "."]).unwrap();
    git(&repo, &["commit", "--quiet", "-m", "Base"]).unwrap();
    fs::write(
        root.join("src/workspace/reply_command.rs"),
        "use super::*;\nfn reply() { Command::new(\"A different reply.\"); }\n",
    )
    .unwrap();
    git(
        &repo,
        &["commit", "--quiet", "-am", "Change only a test message"],
    )
    .unwrap();
    let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
    let found = inputs(&[format!("Install {}", head.trim())], &repo)
        .unwrap()
        .unwrap();
    assert!(found.consumers.is_empty(), "{:?}", found.consumers);
}
