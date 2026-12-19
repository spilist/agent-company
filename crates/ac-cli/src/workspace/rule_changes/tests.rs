use super::{render::render_changes, *};
use serde_json::json;

mod hand_generated;
mod output_binding;

fn rows(result: bool, extra: bool) -> Value {
    json!([[
        "workspace::judges",
        [
            [true, false, false, false, result],
            [false, true, true, extra, !result]
        ]
    ]])
}

#[test]
fn only_changed_rows_become_the_korean_decision_table() {
    let table = render_changes(&rows(false, true), &rows(true, true))
        .unwrap()
        .unwrap();
    assert!(table.contains("| 평가자 자리 | 지명된 소비자 · 작업에 지명된 소비자의 메인 재임 이력 없음 · 평가자가 현재 메인 아님 · 평가자가 보고자 아님 | 평가 불가 | 평가 가능 |"));
    assert!(table.contains("| 평가자 자리 | 지명된 소비자 아님 · 작업에 지명된 소비자의 메인 재임 이력 있음 · 평가자가 현재 메인 · 평가자가 보고자 | 평가 가능 | 평가 불가 |"));
    assert_eq!(table.lines().count(), 4);
}

#[test]
fn identical_rows_do_not_create_a_decision_table() {
    assert_eq!(
        render_changes(&rows(true, false), &rows(true, false)).unwrap(),
        None
    );
}

#[test]
fn changed_formal_files_select_every_affected_suite() {
    let journal = specs(&["crates/ac-cli/src/journal/spec/Workspace.lean".into()]).unwrap();
    assert_eq!(journal.unwrap()[0].executable, "journalspec");
    let schedule =
        specs(&["crates/ac-cli/src/workspace/schedule/spec/Schedule.lean".into()]).unwrap();
    assert_eq!(schedule.unwrap()[0].executable, "schedulespec");
    let shared = specs(&["crates/ac-cli/spec/Translate.lean".into()]).unwrap();
    assert_eq!(shared.unwrap().len(), SPECS.len());
    let consumer = specs(&["crates/ac-cli/src/company/mod.rs".into()]).unwrap();
    assert_eq!(consumer.unwrap()[0].executable, "companyspec");
    assert!(uses_generated(
        "if !promise_generated::promise_allowed(is_human, same_thread, true) {}"
    ));
    assert!(uses_generated(
        "use crate::slots::generated as rules; rules::valid()"
    ));
    assert!(!uses_generated(
        "// generated:: ignored\nconst TEXT: &str = \"generated::\";"
    ));
    assert_eq!(
        sampling::normalize_consumer("fn check() { /* ignored */ generated::valid() // ignored\n}"),
        "fn check() { generated::valid() }"
    );
    assert!(
        specs(&["crates/ac-cli/src/new/spec/Unknown.lean".into()])
            .unwrap_err()
            .to_string()
            .contains("Cannot identify the rule suite")
    );
}

#[test]
fn non_ascii_rule_paths_are_not_git_quoted_away() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "--quiet"]).unwrap();
    git(&repo, &["config", "user.name", "Rule check"]).unwrap();
    git(&repo, &["config", "user.email", "rule-check"]).unwrap();
    git(&repo, &["commit", "--quiet", "--allow-empty", "-m", "Base"]).unwrap();
    let file = repo.join("crates/ac-cli/src/journal/spec/Workspace/변경.lean");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "-- changed\n").unwrap();
    git(&repo, &["add", file.to_str().unwrap()]).unwrap();
    git(&repo, &["commit", "--quiet", "-m", "Change a rule"]).unwrap();
    let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
    let inputs = inputs(&[format!("Install {}", head.trim()), "Hold".into()], &repo)
        .unwrap()
        .unwrap();
    assert_eq!(inputs.specs.unwrap()[0].executable, "journalspec");
}

#[test]
fn a_rule_file_moved_out_of_its_suite_is_still_compared() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    fs::create_dir_all(repo.join("crates/ac-cli/src/journal/spec")).unwrap();
    let old = repo.join("crates/ac-cli/src/journal/spec/Seat.lean");
    fs::write(&old, "theorem old_rule : True := by trivial\n").unwrap();
    git(&repo, &["init", "--quiet"]).unwrap();
    git(&repo, &["config", "user.name", "Rule check"]).unwrap();
    git(&repo, &["config", "user.email", "rule-check"]).unwrap();
    git(&repo, &["add", "."]).unwrap();
    git(&repo, &["commit", "--quiet", "-m", "Add a rule"]).unwrap();
    fs::create_dir(repo.join("renamed")).unwrap();
    git(
        &repo,
        &[
            "mv",
            "crates/ac-cli/src/journal/spec/Seat.lean",
            "renamed/Seat.lean",
        ],
    )
    .unwrap();
    git(&repo, &["commit", "--quiet", "-am", "Move the rule"]).unwrap();
    let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
    let found = inputs(&[format!("Install {}", head.trim())], &repo)
        .unwrap()
        .unwrap()
        .specs
        .unwrap();
    assert_eq!(found[0].executable, "journalspec");
}

#[test]
fn every_changed_direct_generated_consumer_selects_comparison_evidence() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "--quiet"]).unwrap();
    git(&repo, &["config", "user.name", "Rule check"]).unwrap();
    git(&repo, &["config", "user.email", "rule-check"]).unwrap();
    let consumer = repo.join("crates/ac-cli/src/slots/mod.rs");
    fs::create_dir_all(consumer.parent().unwrap()).unwrap();
    fs::write(
        &consumer,
        "fn count() -> bool { generated::valid_count(1) }\n",
    )
    .unwrap();
    git(&repo, &["add", "."]).unwrap();
    git(&repo, &["commit", "--quiet", "-m", "Base"]).unwrap();
    fs::write(
        &consumer,
        "fn count() -> bool { generated::valid_count(1) && true }\n",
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
    assert_eq!(found.consumers, vec!["crates/ac-cli/src/slots/mod.rs"]);
    assert_eq!(found.specs.unwrap()[0].executable, "journalspec");
}

#[test]
fn both_git_object_id_lengths_are_installation_commits() {
    assert!(valid_commit(&"a".repeat(40)));
    assert!(valid_commit(&"b".repeat(64)));
    assert!(!valid_commit(&"a".repeat(39)));
    assert!(!valid_commit(&"a".repeat(65)));
    assert!(
        install_commit(&[
            format!("Install {}", "a".repeat(40)),
            format!("Install {}", "b".repeat(64))
        ])
        .unwrap_err()
        .to_string()
        .contains("only one installed commit")
    );
}

#[test]
fn cached_evidence_is_bound_to_its_comparison_inputs() {
    let base = Inputs {
        repo: PathBuf::from("repo"),
        base: "a".repeat(40),
        commit: "b".repeat(40),
        specs: Some(vec![SPECS[0]]),
        consumers: Vec::new(),
        generated: false,
    };
    let different_suite = Inputs {
        specs: Some(vec![SPECS[1]]),
        repo: base.repo.clone(),
        base: base.base.clone(),
        commit: base.commit.clone(),
        consumers: Vec::new(),
        generated: false,
    };
    let different_base = Inputs {
        repo: PathBuf::from("repo"),
        base: "c".repeat(40),
        commit: "b".repeat(40),
        specs: Some(vec![SPECS[0]]),
        consumers: Vec::new(),
        generated: false,
    };
    assert_ne!(cache_key(&base), cache_key(&different_suite));
    assert_ne!(cache_key(&base), cache_key(&different_base));
}

#[test]
fn truncated_cached_evidence_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    cache_store(temp.path(), "key", "complete rows").unwrap();
    assert_eq!(
        cache_read(temp.path(), "key").unwrap().as_deref(),
        Some("complete rows")
    );
    fs::write(temp.path().join("rule-changes/key.md"), "digest\ntruncated").unwrap();
    assert!(
        cache_read(temp.path(), "key")
            .unwrap_err()
            .to_string()
            .contains("content digest")
    );
    cache_store(temp.path(), "other", "another complete table").unwrap();
    fs::copy(
        temp.path().join("rule-changes/other.md"),
        temp.path().join("rule-changes/key.md"),
    )
    .unwrap();
    assert!(
        cache_read(temp.path(), "key")
            .unwrap_err()
            .to_string()
            .contains("content digest")
    );
}

#[test]
fn duplicate_sampled_identities_are_refused() {
    let duplicate_case = json!([[
        "workspace::judges",
        [
            [true, false, false, false, false],
            [true, false, false, false, true]
        ]
    ]]);
    assert!(
        render_changes(&duplicate_case, &duplicate_case)
            .unwrap_err()
            .to_string()
            .contains("conflicting results")
    );
    let duplicate_rule = json!([
        ["workspace::judges", [[true, false, false, false, false]]],
        ["workspace::judges", [[true, false, false, false, true]]]
    ]);
    assert!(
        render_changes(&duplicate_rule, &duplicate_rule)
            .unwrap_err()
            .to_string()
            .contains("conflicting results")
    );
}

#[test]
fn a_changed_generator_without_its_rule_rows_is_refused() {
    let before = json!([
        ["generated-output::provider::category", [["old category"]]],
        ["provider::category", [[97, 0]]]
    ]);
    let generated_only = json!([
        ["generated-output::provider::category", [["wrong category"]]],
        ["provider::category", [[97, 0]]]
    ]);
    assert!(
        render_changes(&before, &generated_only)
            .unwrap_err()
            .to_string()
            .contains("changed without a changed sampled rule")
    );
    let both = json!([
        ["generated-output::provider::category", [["new category"]]],
        ["provider::category", [[97, 1]]]
    ]);
    let table = render_changes(&before, &both).unwrap().unwrap();
    assert!(table.contains("| provider::category |"), "{table}");
    assert!(!table.contains("generated-output"), "{table}");

    let board = json!([
        ["generated-output::board::settled", [["old settled"]]],
        ["board-source::shown", [[20]]]
    ]);
    let hidden_board_change = json!([
        ["generated-output::board::settled", [["wrong settled"]]],
        ["board-source::shown", [[21]]]
    ]);
    assert!(
        render_changes(&board, &hidden_board_change)
            .unwrap_err()
            .to_string()
            .contains("changed without a changed sampled rule")
    );
}

#[test]
fn an_assembled_output_must_retain_every_fragment() {
    let before = json!([
        ["generated-output::compose::one", [["one"]]],
        ["generated-output::compose::two", [["two"]]],
        ["generated-output::compose::assembled", [["onetwo"]]]
    ]);
    let omitted = json!([
        ["generated-output::compose::one", [["one"]]],
        ["generated-output::compose::two", [["two"]]],
        ["generated-output::compose::assembled", [["one"]]]
    ]);
    assert!(
        render_changes(&before, &omitted)
            .unwrap_err()
            .to_string()
            .contains("omits its changed fragment generated-output::compose::two")
    );
    let separate_model = json!([
        [
            "generated-output::publication::assembled",
            [["generated Rust"]]
        ],
        [
            "generated-output::publication::tla",
            [["separate TLA model"]]
        ]
    ]);
    assert!(
        render_changes(&separate_model, &separate_model)
            .unwrap()
            .is_none()
    );
}

#[test]
fn every_generated_form_is_checked_before_sampling() {
    assert!(generated_path(".github/ISSUE_TEMPLATE/Design.md"));
    assert!(generated_path("crates/ac-cli/src/company/generated.rs"));
    assert!(generated_path(
        "crates/ac-cli/src/journal/spec/generated/ScheduleRules.tla"
    ));
    assert!(generated_path("web/src/compose.generated.ts"));
}

#[test]
fn provider_source_edits_are_not_hidden_by_a_real_sample_change() {
    let before = json!([
        ["generated-output::provider::maximum_length", [["64"]]],
        ["generated-output::provider::category", [["0, 1"]]],
        ["generated-output::provider::transition", [["1, 2"]]],
        ["generated-output::provider::invalid_category", [["0"]]],
        [
            "generated-output::provider::table",
            [["const MAX_LENGTH: usize = 64; CATEGORY: [0, 1]; TRANSITION: 1, 2; unwrap_or(0)"]]
        ],
        ["provider::maximum_length", [[64]]]
    ]);
    let after = json!([
        ["generated-output::provider::maximum_length", [["63"]]],
        ["generated-output::provider::category", [["0, 1"]]],
        ["generated-output::provider::transition", [["1, 2"]]],
        ["generated-output::provider::invalid_category", [["0"]]],
        [
            "generated-output::provider::table",
            [[
                "const MAX_LENGTH: usize = 63 + 1; CATEGORY: [0, 1]; TRANSITION: 1, 2; unwrap_or(0)"
            ]]
        ],
        ["provider::maximum_length", [[63]]]
    ]);
    assert!(
        render_changes(&before, &after)
            .unwrap_err()
            .to_string()
            .contains("outside its sampled rule data")
    );
}

#[test]
fn a_changed_issue_alternative_count_keeps_its_templates() {
    let before = json!([
        ["generated-output::issues::minimum", [[2]]],
        ["generated-output::issues::note_encoded", [["note 2"]]],
        [
            "generated-output::issues::source",
            [["heading\nnote 2\nfooter"]]
        ],
        [
            "generated-output::issues::design",
            [["at least 2 other alternatives\n| Alternative 1 | | |\n| Alternative 2 | | |\n"]]
        ],
        [
            "generated-output::issues::note",
            [["at least 2 other alternatives\n| Alternative 1 | | |\n| Alternative 2 | | |\n"]]
        ],
        ["issues::minimum_alternatives", [[2]]]
    ]);
    let after = json!([
        ["generated-output::issues::minimum", [[3]]],
        ["generated-output::issues::note_encoded", [["note 3"]]],
        [
            "generated-output::issues::source",
            [["heading\nnote 3\nfooter"]]
        ],
        [
            "generated-output::issues::design",
            [[
                "at least 3 other alternatives\n| Alternative 1 | | |\n| Alternative 2 | | |\n| Alternative 3 | | |\n"
            ]]
        ],
        [
            "generated-output::issues::note",
            [[
                "at least 3 other alternatives\n| Alternative 1 | | |\n| Alternative 2 | | |\n| Alternative 3 | | |\n"
            ]]
        ],
        ["issues::minimum_alternatives", [[3]]]
    ]);
    let table = render_changes(&before, &after).unwrap().unwrap();
    assert!(
        table.contains("| issues::minimum_alternatives |"),
        "{table}"
    );
}

#[test]
fn an_install_with_no_rule_change_is_checked_not_absent() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "--quiet"]).unwrap();
    git(&repo, &["config", "user.name", "Rule check"]).unwrap();
    git(&repo, &["config", "user.email", "rule-check"]).unwrap();
    git(&repo, &["commit", "--quiet", "--allow-empty", "-m", "Base"]).unwrap();
    git(
        &repo,
        &["commit", "--quiet", "--allow-empty", "-m", "Change"],
    )
    .unwrap();
    let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
    assert_eq!(for_options_in(&["Hold".into()], &repo).unwrap(), None);
    assert_eq!(
        for_options_in(&[format!("Install {}", head.trim()), "Hold".into()], &repo).unwrap(),
        Some(None)
    );
}

#[ignore = "requires the host Lean toolchain"]
#[test]
fn a_real_judge_seat_change_becomes_two_korean_rows() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    git(
        Path::new("."),
        &[
            "clone",
            "--shared",
            "--quiet",
            source.to_str().unwrap(),
            repo.to_str().unwrap(),
        ],
    )
    .unwrap();
    let seat = repo.join("crates/ac-cli/src/journal/spec/Workspace/Seat.lean");
    let before = fs::read_to_string(&seat).unwrap();
    let after = before
        .replace(
            "live && (named || !reporter)",
            "live && (named || reporter)",
        )
        .replace(
            "judges false true true true = false",
            "judges false true true true = true",
        )
        .replace(
            "judges false true true false = true",
            "judges false true true false = false",
        );
    assert_ne!(before, after);
    fs::write(&seat, after).unwrap();
    git(
        &repo,
        &["add", "crates/ac-cli/src/journal/spec/Workspace/Seat.lean"],
    )
    .unwrap();
    let commit = Command::new("git")
        .args([
            "-c",
            "user.name=Rule check",
            "-c",
            "user.email=rule-check",
            "commit",
            "--quiet",
            "-m",
            "Change the judge seat",
        ])
        .current_dir(&repo)
        .status()
        .unwrap();
    assert!(commit.success());
    let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
    let table = for_options_in(&[format!("Install {}", head.trim()), "Hold".into()], &repo)
        .unwrap()
        .unwrap()
        .unwrap();
    let fixture =
        fs::read_to_string(source.join("web/tests/fixtures/judge-rule-changes.txt")).unwrap();
    assert_eq!(table, fixture);
    assert_eq!(table.lines().count(), 4);
}
