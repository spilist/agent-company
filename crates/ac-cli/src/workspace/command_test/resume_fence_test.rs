use super::*;

#[test]
fn restart_assignment_fences_the_exact_wait_and_newer_authorized_comment() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let taken = w.apply("resume-take", "worker-a", json!({"operation":"take","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"]}));
    let expected = thread(&w, &task)["basis"]["task"]["expected"].clone();
    w.apply("resume-wait-1", "worker-a", json!({"operation":"wait","task":task,"expected":expected,"sortie":taken["result"]["key"],"reason":"Need an answer","resume_when":"Main responds","uncertain":false}));
    w.apply(
        "resume-answer",
        "commander",
        json!({"operation":"comment","thread":task,"body":"Continue"}),
    );
    let assignment = |report: &str, trigger: &str| json!({"operation":"assign","thread":task,"generation":thread(&w,&task)["generation"],"expected":thread(&w,&task)["basis"]["task"]["expected"],"session":"worker-b","reason":"Resume after answer","resume_report":report,"resume_trigger":trigger});
    w.reject(
        "resume-no-trigger",
        "worker-a",
        assignment("ws-resume-wait-1", "missing"),
    );
    w.apply("resume-wait-2", "worker-a", json!({"operation":"wait","task":task,"expected":expected,"sortie":taken["result"]["key"],"reason":"Still waiting","resume_when":"Main responds again","uncertain":false}));
    w.reject(
        "resume-stale-wait",
        "worker-a",
        assignment("ws-resume-wait-1", "resume-answer"),
    );
    w.reject(
        "resume-old-answer",
        "worker-a",
        assignment("ws-resume-wait-2", "resume-answer"),
    );
    w.apply(
        "resume-answer-2",
        "commander",
        json!({"operation":"comment","thread":task,"body":"Now continue"}),
    );
    w.apply(
        "resume-assign",
        "worker-a",
        assignment("ws-resume-wait-2", "resume-answer-2"),
    );
    assert_eq!(thread(&w, &task)["session"], "worker-b");
}
