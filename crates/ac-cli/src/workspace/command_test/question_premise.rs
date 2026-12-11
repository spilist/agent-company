use super::*;

#[test]
fn a_question_binds_actor_origin_and_premise_without_invalidating_other_threads() {
    let w = Workspace::new();
    let main = start(&w);
    let q = w.apply("question", "worker-a", question(&w, &main, "worker-b"))["result"].clone();
    let response = json!({"operation":"answer","thread":main,"question":"question","basis":q["response_basis"],"body":"Installation"});
    w.reject("wrong-person", "commander", response.clone());
    w.apply("other-input","commander",json!({"operation":"discuss","target":{"kind":"main"},"body":"An unrelated thread","session":null}));
    w.apply("answer", "worker-b", response.clone());
    w.apply("answer", "worker-b", response);
    let view = w.show();
    let answer = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "answer")
        .unwrap();
    assert_eq!(answer["actor"], "worker-b");
    let mut fabricated = interpret(&w, &main);
    fabricated["source"] = answer["source"].clone();
    w.reject("agent-as-human", "worker-a", fabricated);
    let q = w.apply(
        "next-question",
        "worker-a",
        question(&w, &main, "commander"),
    )["result"]
        .clone();
    w.apply(
        "new-input",
        "commander",
        json!({"operation":"comment","thread":main,"body":"Wait, there is a new constraint."}),
    );
    // New input alone does not stale the question: the answer still binds.
    w.apply(
        "premise-answer",
        "commander",
        json!({"operation":"answer","thread":main,"question":"next-question","basis":q["response_basis"],"body":"Whole first use"}),
    );
    let view = w.show();
    assert_eq!(view["questions"][1]["state"], "answered");
    let q2 = w.apply(
        "third-question",
        "worker-a",
        question(&w, &main, "commander"),
    )["result"]
        .clone();
    let now = thread(&w, &main);
    w.apply(
        "changed-context",
        "worker-a",
        json!({"operation":"context","thread":main,"revision":now["revision"],"target":now["target"],"reason":"The conversation target changed."}),
    );
    w.reject("stale-answer", "commander", json!({"operation":"answer","thread":main,"question":"third-question","basis":q2["response_basis"],"body":"Whole first use"}));
    let mut repaired = question(&w, &main, "commander");
    repaired["supersedes"] = json!("third-question");
    w.apply("revised-question", "worker-a", repaired);
    let view = w.show();
    let third = view["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == "third-question")
        .unwrap();
    assert_eq!(third["superseded_by"], "revised-question");
    let revised = view["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == "revised-question")
        .unwrap();
    assert_eq!(revised["current"], true);
}
