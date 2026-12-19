use super::*;

#[test]
fn an_unrelated_new_question_leaves_the_earlier_decision_open_and_answerable() {
    let mut w = Workspace::new();
    let main = start(&w);
    let ask = |w: &Workspace, key: &str, body: &str, supersedes: Option<&str>| {
        let mut q = question(w, &main, "commander");
        q["body"] = json!(body);
        q["supersedes"] = json!(supersedes);
        w.apply(key, "worker-a", q)["result"].clone()
    };
    let answer = |w: &Workspace, q: &Value, text: &str| {
        w.apply(
            &format!("answer-{}", q["id"].as_str().unwrap()),
            "commander",
            json!({"operation":"answer","thread":main,"question":q["id"],"basis":q["response_basis"],"body":text}),
        );
    };
    let decisions = |w: &Workspace| -> Vec<String> {
        let mut ids: Vec<String> = w.show()["decisions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["question"].as_str().unwrap().to_owned())
            .collect();
        ids.sort();
        ids
    };
    let a = ask(&w, "a", "Hold the first change?", None);
    let b = ask(&w, "b", "Install the second change?", None);
    assert_eq!(b["supersedes"], Value::Null);
    assert_eq!(decisions(&w), ["a", "b"]);
    assert_eq!(
        ask(&w, "a-again", "Hold the first change?", None)["id"],
        "a"
    );
    let c = ask(&w, "c", "Hold the first change, after the fix?", Some("a"));
    assert_eq!(c["supersedes"], "a");
    assert_eq!(decisions(&w), ["b", "c"]);
    let stale = json!({"operation":"answer","thread":main,"question":"a","basis":a["response_basis"],"body":"Yes"});
    w.reject("a-late", "commander", stale);
    answer(&w, &b, "Install");
    w.stop();
    w.start();
    assert_eq!(decisions(&w), ["c"]);
    let show = w.show();
    let state = |id: &str| {
        show["questions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|q| q["id"] == id)
            .unwrap()["state"]
            .clone()
    };
    assert_eq!(state("c"), "yours");
    assert_eq!(state("b"), "answered");
    assert_eq!(state("a"), "superseded");
    let d = ask(&w, "d", "Retire the old role?", None);
    assert_eq!(decisions(&w), ["c", "d"]);
    answer(&w, &d, "Keep it");
    assert_eq!(decisions(&w), ["c"]);
    answer(&w, &c, "Hold");
    assert_eq!(decisions(&w), Vec::<String>::new());
    w.reject("not-last", "worker-a", {
        let mut q = question(&w, &main, "commander");
        q["supersedes"] = json!("b");
        q
    });
}
