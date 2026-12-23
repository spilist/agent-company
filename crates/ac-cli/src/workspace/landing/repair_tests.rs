use super::*;

#[test]
fn a_ci_repair_says_what_became_of_the_same_tree_rerun() {
    let work = Work {
        task: "t".into(),
        report: "r".into(),
        commit: "c".into(),
    };
    let body = |rerun: Option<&str>| {
        let mut observed = json!({"ci":"failure","run_id":"9","failed_jobs":["rust"]});
        if let Some(rerun) = rerun {
            observed["rerun"] = json!(rerun);
        }
        retry_body(&work, &observed, 0, 0)
    };
    assert!(body(Some("9:1")).contains("같은 트리에서 한 번 재실행했지만 다시 실패했습니다"));
    assert!(body(Some("failed")).contains("재실행을 요청하지 못했습니다"));
    assert!(body(Some("unavailable")).contains("실행 식별자가 없어"));
    assert!(body(Some("expired")).contains("30분 안에 새 실행이 보이지 않았습니다"));
    assert!(body(None).contains("재실행하지 않았습니다"));
    assert!(body(Some("9:1")).contains("시험 실패: rust"));
}
