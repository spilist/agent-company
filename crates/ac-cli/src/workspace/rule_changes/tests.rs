use super::{
    super::rule_decision::{WHOLE_TABLE, fits_phone},
    *,
};
use serde_json::json;

const JUDGES: &str = include_str!("../../../../../web/tests/fixtures/judge-rule-changes.txt");

const NOTHING: &str = "※ 규칙 파일이 바뀌지 않아 비교할 규칙이 없음\n";

fn sampled(rules: &[Value]) -> Samples {
    serde_json::from_value::<Vec<(String, Box<RawValue>)>>(json!(rules))
        .unwrap()
        .into_iter()
        .collect()
}

fn section(before: &[Value], after: &[Value], generated: &[&str]) -> String {
    let text = table::changed(&sampled(before), &sampled(after), generated, &[]).unwrap();
    let phone = text.split(WHOLE_TABLE).next().unwrap().to_owned();
    assert!(fits_phone(&phone), "{phone}");
    phone
}

fn judges(reporter: bool) -> Value {
    json!([
        "workspace::judges",
        [
            [false, true, true, false, !reporter],
            [false, true, true, true, reporter],
            [true, false, false, false, true]
        ]
    ])
}

fn grid(rule: &str, guards: usize, result: impl Fn(usize) -> bool) -> Value {
    let rows = (0..1usize << guards)
        .map(|at| {
            let inputs = (0..guards).map(|bit| at >> bit & 1 == 1);
            json!([["Claim"], inputs.collect::<Vec<_>>(), result(at)])
        })
        .collect::<Vec<_>>();
    json!([rule, rows])
}

#[test]
fn only_the_changed_judge_rows_become_the_korean_table() {
    assert_eq!(section(&[judges(false)], &[judges(true)], &[]), JUDGES);
    let row = JUDGES.lines().last().unwrap();
    assert!(!fits_phone(&format!("{JUDGES}{row}\n")));
}

#[test]
fn a_third_judge_row_fails_the_check() {
    let side = |to| {
        let row = |a, b| json!([a, b, b, false, to]);
        let rows = [row(false, true), row(true, false), row(true, true)];
        sampled(&[json!([words::JUDGE_RULE, rows])])
    };
    let shown = table::changed(&side(false), &side(true), &[], &[]);
    assert!(shown.unwrap_err().contains("3 changed rows"));
}

#[test]
fn nothing_uncompared_is_left_out() {
    let same = [judges(false)];
    assert_eq!(
        section(&same, &same, &[]),
        "※ 비교한 규칙 1개에서 바뀐 결과 없음\n"
    );
    assert_eq!(section(&[], &[], &[]), NOTHING);
    let limit = json!(["compose::limits", [["receiptTimeoutMs", 16000]]]);
    let both = [judges(false), limit];
    assert_eq!(
        section(&both[..1], &both, &[]),
        "※ 비교한 규칙 1개에서 바뀐 결과 없음\n\n\
         ※ 새로 생겨 이전 빌드와 비교하지 못한 규칙 1개: compose::limits(코드 이름)\n"
    );
    assert_eq!(
        section(&both, &both[..1], &[]),
        "※ 비교한 규칙 1개에서 바뀐 결과 없음\n\n\
         ※ 없어져 새 빌드와 비교하지 못한 규칙 1개: compose::limits(코드 이름)\n"
    );
    let file = "crates/ac-cli/src/journal/spec/generated/ReceiptRules.tla";
    let shown = "※ 표에서 비교하지 않은 생성 파일 1개: generated/ReceiptRules.tla\n";
    assert_eq!(section(&[], &[], &[file]), shown);
    assert_eq!(
        section(&[judges(false)], &[judges(true)], &[file]),
        format!("{JUDGES}\n{shown}")
    );
}

#[test]
fn a_changed_constant_shows_both_values_with_the_rows() {
    let diff = "--- a/R.tla\n+++ b/R.tla\n-ReceiptTimeoutMs == 15000\n+ReceiptTimeoutMs == 16000\n\
                -export const receiptTimeoutMs = 15000;\n+export const receiptTimeoutMs = 16000;\n\
                -pub const SAME: u64 = 1;\n+pub const SAME: u64 = 1;\n+let next = call();\n";
    let found = constants(diff);
    assert_eq!(found, ["ReceiptTimeoutMs 15000 → 16000"]);
    let files = ["a/generated/R.tla", "web/src/compose.generated.ts"];
    let before = sampled(&[judges(false)]);
    let after = sampled(&[judges(true)]);
    let text = table::changed(&before, &after, &files, &found).unwrap();
    assert_eq!(
        text,
        format!(
            "{JUDGES}\n※ 표에서 비교하지 않음: ReceiptTimeoutMs 15000 → 16000 · 바뀐 생성 파일 2개\n"
        )
    );
    assert!(fits_phone(&text), "{text}");
}

#[test]
fn thousands_of_rows_become_one() {
    let text = section(
        &[grid("journal::refusal", 12, |_| true)],
        &[grid("journal::refusal", 12, |at| at < 96)],
        &[],
    );
    assert_eq!(text.lines().count(), 3, "{text}");
    let refusal = |at| [grid("journal::refusal", 12, move |n| n < at)];
    let full = table::changed(&sampled(&refusal(4096)), &sampled(&refusal(96)), &[], &[]).unwrap();
    let (_, whole) = full.split_once(WHOLE_TABLE).unwrap();
    assert!(
        whole.len() <= 4000 && whole.contains("크기 한도로 뺀 행"),
        "{whole}"
    );
    assert!(
        text.contains("| 과업 동작 거절 | 같은 입력 4096가지 중 4000가지 바뀜 · 예: Claim, "),
        "{text}"
    );
}

#[test]
fn a_new_only_input_is_named() {
    let old = json!(["journal::action_word", [[["Claim"], "claim"]]]);
    let mut rows = vec![json!([["Claim"], "claim"]), json!([["Resume"], "resume"])];
    let one = section(
        std::slice::from_ref(&old),
        &[json!(["journal::action_word", rows])],
        &[],
    );
    assert!(
        one.contains("| 과업 동작의 이름 | 이어서 하기 | 새로 생김 | \"resume\" |"),
        "{one}"
    );
    rows.extend((0..40).map(|at| json!([[format!("Extra{at}")], "extra"])));
    let many = section(&[old], &[json!(["journal::action_word", rows])], &[]);
    assert!(
        many.contains(
            "같은 입력은 결과가 같고 달라진 입력은 비교 못 한 규칙 1개: 과업 동작의 이름"
        ),
        "{many}"
    );
}

#[test]
fn a_long_changed_case_still_says_that_new_inputs_were_not_compared() {
    let rule = |result: bool, extra: usize| {
        let mut rows = vec![json!([["Report"], "long words ".repeat(40), result])];
        rows.extend((0..extra).map(|at| json!([["Extra"], at, true])));
        json!(["schedule::due", rows])
    };
    let text = section(&[rule(true, 0)], &[rule(false, 40)], &[]);
    assert!(
        text.contains("… · 비교 못 한 입력 40가지 | 예 | 아니요 |"),
        "{text}"
    );
}

#[test]
fn rows_come_before_names_and_every_rule_without_a_row_is_counted() {
    let side = |result: bool| {
        (0..30)
            .map(|at| json!([format!("schedule::due_{at}"), [[["Claim"], result]]]))
            .collect::<Vec<_>>()
    };
    let text = section(&side(true), &side(false), &["a/generated.rs"]);
    let rows = text.matches("| 예 | 아니요 |").count();
    assert!(rows > 0, "{text}");
    let left = 30 - rows;
    assert!(text.contains(&format!("바뀐 규칙 {left}개")), "{text}");
}

#[test]
fn no_changed_suite_is_skipped() {
    let specs = ["journal", "docs"].map(|domain| format!("crates/ac-x/src/{domain}/spec"));
    let specs = specs.into();
    let names = |paths: &[&str]| {
        suites(paths, &specs).map(|found| found.iter().map(|root| suite(root)).collect::<Vec<_>>())
    };
    let journal = "crates/ac-x/src/journal/spec/Workspace/변경.lean";
    assert_eq!(names(&[journal]).unwrap(), ["journalspec"]);
    let top = [
        "crates/ac-x/src/journal/spec/Workspace.lean",
        "crates/ac-x/src/journal/spec/Main.lean",
    ];
    for path in top {
        assert_eq!(names(&[path]).unwrap(), ["journalspec"]);
    }
    assert_eq!(names(&[top[0], journal]).unwrap(), ["journalspec"]);
    let build = "crates/ac-x/src/docs/spec/lakefile.toml";
    assert_eq!(names(&[build]).unwrap(), ["docspec"]);
    assert_eq!(generated(&["docs/Concept Map.md"]).len(), 1);
    for shared in ["lean-toolchain", "crates/ac-cli/spec/Translate.lean"] {
        assert_eq!(names(&[shared]).unwrap().len(), specs.len());
    }
    assert!(names(&["crates/ac-cli/src/new/spec/New.lean"]).is_err());
}

#[test]
fn editing_a_caller_is_not_refused() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path();
    let run = |args: &[&str]| git(repo, args).unwrap().trim().to_owned();
    run(&["init", "--quiet"]);
    let commit = |path: &str, text: &str| {
        let path = repo.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        run(&["add", "."]);
        run(&[
            "-c",
            "user.name=Rule check",
            "-c",
            "user.email=rule-check",
            "commit",
            "--quiet",
            "-m",
            "Change",
        ]);
        run(&["rev-parse", "HEAD"])
    };
    let caller = "crates/ac-cli/src/slots/caller.rs";
    let base = commit(caller, "fn old() -> bool { generated::valid() }\n");
    let edited = commit(caller, "fn new() -> bool { !generated::valid() }\n");
    let shown = |commit: &str| evidence(repo, &base, commit).unwrap()["observation"].clone();
    assert_eq!(shown(&edited), NOTHING);
    let generated = commit(
        "crates/ac-cli/src/slots/generated.rs",
        "pub fn valid() {}\n",
    );
    assert_eq!(
        shown(&generated),
        "※ 표에서 비교하지 않은 생성 파일 1개: slots/generated.rs\n"
    );
}

#[test]
fn a_changed_action_rule_names_the_field_and_keeps_its_whole_list() {
    let rule = |from: &str, guards: &[&str], clear: bool| {
        let guards = guards.iter().map(|guard| [guard]).collect::<Vec<_>>();
        json!([
            "journal::action_rule",
            [[
                ["Wait"],
                [
                    ["Wait"],
                    [["Running"], [from]],
                    ["Waiting"],
                    guards,
                    false,
                    false,
                    clear
                ]
            ]]
        ])
    };
    let before = rule("Reported", &["Mission", "Owner"], false);
    for (after, cells) in [
        (
            rule("Reported", &["Mission", "Consumer"], false),
            "조건 삭제: 담당자 본인 | 조건 추가: 판정할 사람 본인",
        ),
        (
            rule("Reported", &["Mission", "Consumer"], true),
            "조건 삭제: 담당자 본인 / 담당자 비움: 아니요 | 조건 추가: 판정할 사람 본인 / 담당자 비움: 예",
        ),
        (
            rule("Reported", &["Mission", "Owner", "Owner"], false),
            "조건 2개 | 조건 3개",
        ),
        (
            rule("Ready", &["Mission", "Owner"], false),
            "시작 단계: 진행 중, 보고됨 | 시작 단계: 진행 중, **시작 전**",
        ),
        (
            rule("Reported", &["Mission", "Owner"], true),
            "담당자 비움: 아니요 | 담당자 비움: 예",
        ),
    ] {
        let text = section(std::slice::from_ref(&before), &[after], &[]);
        let row = format!("| 과업 동작의 조건 | 기다리기 | {cells} |\n");
        assert!(text.contains(&row), "{text}");
    }
}

#[test]
fn a_new_or_removed_action_is_named_beside_a_changed_one() {
    let rule = |guards: &[&str]| {
        let guards = guards.iter().map(|guard| [guard]).collect::<Vec<_>>();
        json!([
            ["Report"],
            [
                ["Report"],
                [["Running"]],
                ["Reported"],
                guards,
                false,
                false,
                false
            ]
        ])
    };
    let resume = json!([
        ["Resume"],
        [
            ["Resume"],
            [["Waiting"]],
            ["Running"],
            [["Released"]],
            false,
            true,
            false
        ]
    ]);
    let side = |rows: &[Value]| [json!(["journal::action_rule", rows])];
    let (old, new) = (rule(&["Owner"]), rule(&["Owner", "Unheld"]));
    let shown = |before: &[Value], after: &[Value]| {
        table::changed(
            &sampled(&side(before)),
            &sampled(&side(after)),
            &["a/b.rs"; 9],
            &[],
        )
        .unwrap()
    };
    let added = shown(std::slice::from_ref(&old), &[new.clone(), resume.clone()]);
    let phone = added.split(WHOLE_TABLE).next().unwrap();
    assert!(
        phone.contains("조건 추가: 기다리는 선행 과업 없음"),
        "{added}"
    );
    let removed = shown(&[old, resume], &[new]);
    assert!(
        removed.contains("이어서 하기") && removed.contains("없어짐"),
        "{removed}"
    );
}

#[test]
fn markdown_in_a_sample_stays_text() {
    let side = |text: &str| json!(["schedule::due", [["*a* [b](c) `d` | e", text]]]);
    let text = section(&[side("x_y_")], &[side("**z**")], &[]);
    assert!(
        text.contains(r#"| "\*a\* \[b\](c) \`d\` \| e" | "x\_y\_" | "\*\*z\*\*" |"#),
        "{text}"
    );
}

#[test]
fn overflowing_notices_keep_the_compared_count() {
    let kept: Vec<Value> = (0..407)
        .map(|at| grid(&format!("journal::same_{at}"), 1, |_| true))
        .collect();
    let added = |side: &str| -> Vec<Value> {
        (0..40)
            .map(|at| grid(&format!("journal::{side}_rule_number_{at}"), 1, |_| true))
            .chain(kept.clone())
            .collect()
    };
    let long = format!("Command{} \"{}\" → \"b\"", "Descriptions", "a".repeat(2000));
    let text = table::changed(
        &sampled(&added("gone")),
        &sampled(&added("new")),
        &["a/generated.rs"],
        &[long],
    )
    .unwrap();
    let (short, whole) = text.split_once(WHOLE_TABLE).expect(&text);
    assert!(fits_phone(short) && whole.len() <= 4000);
    let fact = short
        .find("비교한 규칙 407개에서 바뀐 결과 없음")
        .expect(short);
    assert!(
        fact < short.find("비교하지 않은 생성 파일 1개").unwrap(),
        "{short}"
    );
    assert!(short.contains("비교하지 못한 규칙 80개"), "{short}");
    assert!(whole.contains("CommandDescriptions"), "{whole}");
}

#[test]
fn a_moved_limit_is_never_reported_as_no_change() {
    let admits = |limit: u64| {
        let rows = [limit - 1, limit, limit + 1].map(|load| json!([load, load <= limit]));
        json!(["worker::load_admits", rows])
    };
    let text = section(
        &[judges(false), admits(2000)],
        &[judges(false), admits(3000)],
        &[],
    );
    assert!(!text.contains("바뀐 결과 없음"), "{text}");
    for part in ["비교 안 함", "2001: 아니요", "3001: 아니요"] {
        assert!(text.contains(part), "{text}");
    }
}
