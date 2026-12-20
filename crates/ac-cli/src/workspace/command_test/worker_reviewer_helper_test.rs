use super::*;

// A reviewer CLI that exits 0 may leave a helper behind. The helper sleeps 3 s and then writes
// helper-late. Waiting 4 s after the receipt shows whether anything from the run still acted.
fn run_with_helper(mode: &str) -> (Fixture, std::process::Output) {
    let f = fixture();
    std::fs::write(f.root.join("fake-mode"), mode).unwrap();
    let commit = format!("commit:{}", f.head);
    let out = reviewer(&f, &["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap()]);
    (f, out)
}

fn assert_nothing_acted_after_receipt(f: &Fixture) {
    std::thread::sleep(std::time::Duration::from_secs(4));
    assert!(!f.root.join("helper-late").exists(), "a helper from the reviewer group acted after the receipt");
}

#[test]
fn a_helper_holding_the_inherited_pipes_neither_hides_the_result_nor_outlives_the_receipt() {
    let (f, out) = run_with_helper("helper-inherit");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let run = success_json(&out);
    assert_eq!(run["status"], "succeeded");
    assert_eq!(run["result"], "fake result");
    assert!(run["receipt"].as_str().is_some());
    assert_nothing_acted_after_receipt(&f);
}

#[test]
fn a_helper_with_its_own_output_does_not_outlive_the_receipt() {
    let (f, out) = run_with_helper("helper-own");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(success_json(&out)["status"], "succeeded");
    assert_nothing_acted_after_receipt(&f);
}

#[test]
fn a_pipe_holder_outside_the_group_fails_the_run_without_a_receipt() {
    let (_f, out) = run_with_helper("helper-escape");
    assert!(!out.status.success());
    let run = success_json(&out);
    assert_eq!(run["status"], "failed");
    assert_eq!(run["receipt"], Value::Null);
    assert!(run["reason"].as_str().unwrap().contains("출력 파이프"), "{run}");
}
