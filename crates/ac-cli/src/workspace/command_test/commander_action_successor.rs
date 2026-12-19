use super::*;

#[test]
fn settled_alongside_question_does_not_let_a_later_respondent_replace_a_commander_question() {
    let (w, thread, _mock) = setup("claude");
    w.apply(
        "commander-q0",
        "worker-a",
        json!({
            "operation":"question","thread":thread,"basis":basis(&w,&thread),
            "body":"장치 Y0에 로그인해 주세요.","options":["했다","나중에"],
            "steps":["장치 Y0에서 ac 로그인"],"respondent":"commander","affects":[]
        }),
    );
    w.apply(
        "alongside-q1",
        "worker-a",
        json!({
            "operation":"question","thread":thread,"basis":basis(&w,&thread),
            "body":"장치 Y1에 로그인해 주세요.","options":["했다","나중에"],
            "steps":["장치 Y1에서 ac 로그인"],"respondent":"commander","affects":[],"alongside":true
        }),
    );
    w.apply(
        "withdraw-q1",
        "worker-a",
        json!({"operation":"withdraw_question","thread":thread,"question":"alongside-q1","reason":"No longer needed."}),
    );
    let q2 = w.apply(
        "worker-q2",
        "worker-a",
        json!({
            "operation":"question","thread":thread,"basis":basis(&w,&thread),
            "body":"작업자 확인 질문인가요?","options":["예","아니오"],
            "respondent":"automat","affects":[]
        }),
    )["result"]
        .clone();
    let view = w.show();
    let q0 = view["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == "commander-q0")
        .unwrap();
    assert_eq!(q0["state"], "yours", "{q0}");
    assert_eq!(q0["current"], true, "{q0}");
    assert!(q0["superseded_by"].is_null(), "{q0}");
    assert_eq!(q2["supersedes"], Value::Null);
    assert_eq!(q2["alongside"], true);
}
