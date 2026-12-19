//! The reviewer's process boundary, without a server or a repository. Lean `reviewerVerdict`,
//! `combineReview` and `Landing/ReviewAction.lean` prove what each verdict leads to.
use super::*;
use std::fs;

/// The handwritten reading in front of Lean `reviewerVerdict`: exit status, bytes and the
/// conditions of the same reviewer double the end-to-end flows run, in a real process.
#[test]
fn reviewer_process_output_reaches_the_proved_verdict() {
    let dir = tempfile::tempdir().unwrap();
    let reviewer = dir.path().join("reviewer");
    crate::process_support::fixture(&reviewer, "github-reviewer");
    let input = json!({"requirements":"r","evidence":[],"diff":"","instruction":include_str!("../../../../../docs/Landing Review Lens.md")});
    let run = |mode: u8| {
        let scenario = json!({"scenario":{"mode":mode}});
        fs::write(dir.path().join("scenario.json"), scenario.to_string()).unwrap();
        github_provider::run_reviewer(&reviewer, &input)
    };
    for (mode, verdict, detail) in [
        (
            0,
            "pass",
            "fake reviewer pass / fake condition pass (fake reviewer observed",
        ),
        (
            8,
            "blocker",
            "fake reviewer blocker / fake condition blocker (diff",
        ),
        (9, "unknown", "검토 없음: 검토자 실행 실패"),
        (
            10,
            "unknown",
            "검토 없음: 검토자 출력이 구조화된 JSON이 아님",
        ),
        (
            13,
            "blocker",
            "fake reviewer pass / fake condition blocker (one",
        ),
        (
            14,
            "unknown",
            "검토 없음: 검토자 verdict가 pass/blocker/unknown 중 하나가 아님",
        ),
    ] {
        let (found, said) = run(mode);
        assert_eq!(
            (found.as_str(), said.contains(detail)),
            (verdict, true),
            "{mode}: {said}"
        );
    }
}
