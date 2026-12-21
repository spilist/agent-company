use serde_json::{Value, json};
use std::fs;

use super::super::presence::Side;
use super::super::{git, inputs, render::render_changes, sampling};

fn init(repo: &std::path::Path) {
    fs::create_dir_all(repo).unwrap();
    git(repo, &["init", "--quiet"]).unwrap();
    git(repo, &["config", "user.name", "Rule check"]).unwrap();
    git(repo, &["config", "user.email", "rule-check"]).unwrap();
}

fn commit(repo: &std::path::Path, message: &str) -> String {
    git(repo, &["add", "."]).unwrap();
    git(repo, &["commit", "--quiet", "-m", message]).unwrap();
    git(repo, &["rev-parse", "HEAD"]).unwrap().trim().to_owned()
}

#[test]
fn a_moved_generated_rule_consumer_records_presence_and_absent_sides() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    init(&repo);
    fs::create_dir_all(repo.join("crates/ac-cli/src/slots")).unwrap();
    fs::write(
        repo.join("crates/ac-cli/src/slots/generated.rs"),
        "pub fn valid() -> bool { true }\n",
    )
    .unwrap();
    let old = repo.join("crates/ac-cli/src/slots/old_module.rs");
    fs::write(&old, "fn old() -> bool { generated::valid() }\n").unwrap();
    let base = commit(&repo, "Base");
    git(
        &repo,
        &[
            "mv",
            "crates/ac-cli/src/slots/old_module.rs",
            "crates/ac-cli/src/slots/new_module.rs",
        ],
    )
    .unwrap();
    let head = commit(&repo, "Move the consumer module");
    let found = inputs(&[format!("Install {head}")], &repo)
        .unwrap()
        .unwrap();
    assert_eq!(
        found.consumer_paths(),
        vec![
            "crates/ac-cli/src/slots/new_module.rs",
            "crates/ac-cli/src/slots/old_module.rs",
        ]
    );
    let new_consumer = found
        .consumers
        .iter()
        .find(|consumer| consumer.path.ends_with("new_module.rs"))
        .unwrap();
    assert!(!new_consumer.base && new_consumer.commit);
    let old_consumer = found
        .consumers
        .iter()
        .find(|consumer| consumer.path.ends_with("old_module.rs"))
        .unwrap();
    assert!(old_consumer.base && !old_consumer.commit);

    let base_tree = sampling::worktree(&repo, &base).unwrap();
    let head_tree = sampling::worktree(&repo, &head).unwrap();
    let before = sampling::consumer_cases(&base_tree.path, &found.consumers, Side::Base).unwrap();
    let after = sampling::consumer_cases(&head_tree.path, &found.consumers, Side::Commit).unwrap();
    let old_at = found
        .consumers
        .iter()
        .position(|consumer| consumer.path.ends_with("old_module.rs"))
        .unwrap();
    let new_at = found
        .consumers
        .iter()
        .position(|consumer| consumer.path.ends_with("new_module.rs"))
        .unwrap();
    assert_eq!(
        before[old_at][1][0][0],
        "fn old() -> bool { generated::valid() }"
    );
    assert_eq!(before[new_at][1][0][0], Value::Null);
    assert_eq!(after[old_at][1][0][0], Value::Null);
    assert_eq!(
        after[new_at][1][0][0],
        "fn old() -> bool { generated::valid() }"
    );
    let before = Value::Array(before);
    let after = Value::Array(after);
    assert_eq!(render_changes(&before, &after).unwrap(), None);

    fs::remove_file(base_tree.path.join(&old_consumer.path)).unwrap();
    let error = sampling::consumer_cases(&base_tree.path, &found.consumers, Side::Base)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("Cannot read generated-rule consumer crates/ac-cli/src/slots/old_module.rs"),
        "{error}"
    );
}

#[test]
fn a_moved_generated_rule_consumer_with_changed_code_requires_review() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    init(&repo);
    fs::create_dir_all(repo.join("crates/ac-cli/src/slots")).unwrap();
    fs::write(
        repo.join("crates/ac-cli/src/slots/generated.rs"),
        "pub fn valid() -> bool { true }\n",
    )
    .unwrap();
    let old = repo.join("crates/ac-cli/src/slots/old_module.rs");
    fs::write(&old, "fn old() -> bool { generated::valid() }\n").unwrap();
    let base = commit(&repo, "Base");
    git(
        &repo,
        &[
            "mv",
            "crates/ac-cli/src/slots/old_module.rs",
            "crates/ac-cli/src/slots/new_module.rs",
        ],
    )
    .unwrap();
    fs::write(
        repo.join("crates/ac-cli/src/slots/new_module.rs"),
        "fn old() -> bool { generated::valid() && true }\n",
    )
    .unwrap();
    let head = commit(&repo, "Move and edit the consumer module");
    let found = inputs(&[format!("Install {head}")], &repo)
        .unwrap()
        .unwrap();
    assert_eq!(
        found.consumer_paths(),
        vec![
            "crates/ac-cli/src/slots/new_module.rs",
            "crates/ac-cli/src/slots/old_module.rs",
        ]
    );
    let base_tree = sampling::worktree(&repo, &base).unwrap();
    let head_tree = sampling::worktree(&repo, &head).unwrap();
    let mut before =
        sampling::consumer_cases(&base_tree.path, &found.consumers, Side::Base).unwrap();
    let mut after =
        sampling::consumer_cases(&head_tree.path, &found.consumers, Side::Commit).unwrap();
    let old_at = found
        .consumers
        .iter()
        .position(|consumer| consumer.path.ends_with("old_module.rs"))
        .unwrap();
    let new_at = found
        .consumers
        .iter()
        .position(|consumer| consumer.path.ends_with("new_module.rs"))
        .unwrap();
    assert_eq!(
        before[old_at][1][0][0],
        "fn old() -> bool { generated::valid() }"
    );
    assert_eq!(before[new_at][1][0][0], Value::Null);
    assert_eq!(after[old_at][1][0][0], Value::Null);
    assert_eq!(
        after[new_at][1][0][0],
        "fn old() -> bool { generated::valid() && true }"
    );
    let unchanged = json!(["workspace::judges", [[true, false, false, false, true]]]);
    before.push(unchanged.clone());
    after.push(unchanged);
    let error = render_changes(&Value::Array(before), &Value::Array(after))
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("changed without a changed sampled rule for consumers"),
        "{error}"
    );
}

#[test]
fn one_removed_and_two_added_identical_consumers_require_review() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    init(&repo);
    fs::create_dir_all(repo.join("crates/ac-cli/src/slots")).unwrap();
    fs::write(
        repo.join("crates/ac-cli/src/slots/generated.rs"),
        "pub fn valid() -> bool { true }\n",
    )
    .unwrap();
    let old = repo.join("crates/ac-cli/src/slots/old_module.rs");
    fs::write(&old, "fn old() -> bool { generated::valid() }\n").unwrap();
    let base = commit(&repo, "Base");
    git(
        &repo,
        &[
            "mv",
            "crates/ac-cli/src/slots/old_module.rs",
            "crates/ac-cli/src/slots/new_module.rs",
        ],
    )
    .unwrap();
    fs::write(
        repo.join("crates/ac-cli/src/slots/extra_module.rs"),
        "fn old() -> bool { generated::valid() }\n",
    )
    .unwrap();
    let head = commit(
        &repo,
        "Move one consumer and add an identical second consumer",
    );
    let found = inputs(&[format!("Install {head}")], &repo)
        .unwrap()
        .unwrap();
    assert_eq!(
        found.consumer_paths(),
        vec![
            "crates/ac-cli/src/slots/extra_module.rs",
            "crates/ac-cli/src/slots/new_module.rs",
            "crates/ac-cli/src/slots/old_module.rs",
        ]
    );
    let base_tree = sampling::worktree(&repo, &base).unwrap();
    let head_tree = sampling::worktree(&repo, &head).unwrap();
    let before = sampling::consumer_cases(&base_tree.path, &found.consumers, Side::Base).unwrap();
    let after = sampling::consumer_cases(&head_tree.path, &found.consumers, Side::Commit).unwrap();
    let extra_at = found
        .consumers
        .iter()
        .position(|consumer| consumer.path.ends_with("extra_module.rs"))
        .unwrap();
    let new_at = found
        .consumers
        .iter()
        .position(|consumer| consumer.path.ends_with("new_module.rs"))
        .unwrap();
    let old_at = found
        .consumers
        .iter()
        .position(|consumer| consumer.path.ends_with("old_module.rs"))
        .unwrap();
    assert_eq!(
        before[old_at][1][0][0],
        "fn old() -> bool { generated::valid() }"
    );
    assert_eq!(before[new_at][1][0][0], Value::Null);
    assert_eq!(before[extra_at][1][0][0], Value::Null);
    assert_eq!(after[old_at][1][0][0], Value::Null);
    assert_eq!(
        after[new_at][1][0][0],
        "fn old() -> bool { generated::valid() }"
    );
    assert_eq!(
        after[extra_at][1][0][0],
        "fn old() -> bool { generated::valid() }"
    );
    let error = render_changes(&Value::Array(before), &Value::Array(after))
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("changed without a changed sampled rule for consumers"),
        "{error}"
    );
}

#[test]
fn a_one_sided_added_consumer_emits_an_absent_side() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    init(&repo);
    git(&repo, &["commit", "--quiet", "--allow-empty", "-m", "Base"]).unwrap();
    let base = git(&repo, &["rev-parse", "HEAD"])
        .unwrap()
        .trim()
        .to_owned();
    let added = repo.join("crates/ac-cli/src/slots/added_rule.rs");
    fs::create_dir_all(added.parent().unwrap()).unwrap();
    fs::write(&added, "fn added() -> bool { generated::valid() }\n").unwrap();
    let head = commit(&repo, "Add a generated-rule consumer");
    let found = inputs(&[format!("Install {head}")], &repo)
        .unwrap()
        .unwrap();
    assert_eq!(
        found.consumer_paths(),
        vec!["crates/ac-cli/src/slots/added_rule.rs"]
    );
    assert!(!found.consumers[0].base && found.consumers[0].commit);
    let base_tree = sampling::worktree(&repo, &base).unwrap();
    let head_tree = sampling::worktree(&repo, &head).unwrap();
    let before = sampling::consumer_cases(&base_tree.path, &found.consumers, Side::Base).unwrap();
    let after = sampling::consumer_cases(&head_tree.path, &found.consumers, Side::Commit).unwrap();
    assert_eq!(before[0][1][0][0], Value::Null);
    assert_eq!(
        after[0][1][0][0],
        "fn added() -> bool { generated::valid() }"
    );
    let error = render_changes(&Value::Array(before), &Value::Array(after))
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("changed without a changed sampled rule for consumers"),
        "{error}"
    );
}

#[test]
fn a_changed_existing_consumer_is_still_refused() {
    let before = json!([[
        "generated-output::consumers::consumer_0",
        [["old consumer"]]
    ]]);
    let after = json!([[
        "generated-output::consumers::consumer_0",
        [["new consumer"]]
    ]]);
    let error = render_changes(&before, &after).unwrap_err().to_string();
    assert!(
        error.contains("changed without a changed sampled rule for consumers"),
        "{error}"
    );
}

#[test]
fn a_changed_consumer_beside_a_changed_judge_seat_keeps_the_table_and_says_so() {
    let judges = |result: bool| {
        json!([
            "workspace::judges",
            [
                [true, false, false, false, result],
                [false, false, false, false, false]
            ]
        ])
    };
    let consumer = |source: &str| json!(["generated-output::consumers::consumer_0", [[source]]]);
    let before = json!([judges(true), consumer("old consumer")]);
    let after = json!([judges(false), consumer("new consumer")]);
    let table = render_changes(&before, &after).unwrap().unwrap();
    assert!(table.starts_with("| 규칙 | 경우 | 전 | 후 |\n"), "{table}");
    assert_eq!(table.matches("| 평가자 자리 |").count(), 1, "{table}");
    assert!(
        table.ends_with("※ 호출 코드 1곳도 바뀜(표에 없음)\n"),
        "{table}"
    );
    let unchanged_rule = json!([judges(true), consumer("new consumer")]);
    let error = render_changes(
        &json!([judges(true), consumer("old consumer")]),
        &unchanged_rule,
    )
    .unwrap_err()
    .to_string();
    assert!(
        error.contains("changed without a changed sampled rule"),
        "{error}"
    );
}
