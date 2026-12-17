//! The reviewer's process boundary and the combined detail, without a server or a repository.
//! Lean `reviewerVerdict`, `combineReview` and `Landing/ReviewAction.lean` prove the verdicts.
use super::*;
use std::fs;

fn work() -> Work {
    Work {
        task: "task".into(),
        report: "report".into(),
        commit: "1".repeat(40),
    }
}

/// The handwritten reading in front of Lean `reviewerVerdict`: exit status, bytes and the
/// conditions of the same reviewer double the end-to-end flows run, in a real process.
#[test]
fn reviewer_process_output_reaches_the_proved_verdict() {
    let dir = tempfile::tempdir().unwrap();
    let reviewer = dir.path().join("reviewer");
    crate::process_support::fixture(&reviewer, "github-reviewer");
    let input = json!({"requirements":"r","evidence":[],"diff":""});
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
    // An internal blocker under an unanswered external review asks for repair with its own basis.
    let request = ("unknown".to_owned(), "Main review required".to_owned());
    let (review, review_detail) = external::combine(run(8), request);
    let observed = json!({"review":review,"review_detail":review_detail});
    let body = repair::retry_body(&work(), &observed, 0, 1);
    assert!(body.contains("fake reviewer blocker") && body.contains("관찰된 주장"));
    assert!(!body.contains("Main review required"), "{body}");
}

/// The detail names only a side that blocked; Lean `combineReview` proves the verdict.
#[test]
fn combined_review_detail_names_the_blocking_side() {
    let verdicts = ["pass", "blocker", "unknown"];
    for internal in verdicts {
        for outside in verdicts {
            let side = |v: &str, who: &str| (v.to_owned(), format!("{who} {v}"));
            let (verdict, detail) = external::combine(side(internal, "in"), side(outside, "out"));
            let blocked = verdict == "blocker";
            assert_eq!(
                (
                    detail.contains(&format!("in {internal}")),
                    detail.contains(&format!("out {outside}"))
                ),
                (
                    !blocked || internal == "blocker",
                    !blocked || outside == "blocker"
                ),
                "{internal} {outside}: {detail}"
            );
        }
    }
}
