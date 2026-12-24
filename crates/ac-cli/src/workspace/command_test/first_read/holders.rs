use super::*;

#[test]
fn work_beyond_the_shown_turns_names_who_must_answer_and_who_holds_it() {
    let w = Workspace::new();
    let main = start(&w);
    let mission = w.apply("goal", "worker-a", interpret(&w, &main))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let make = |key: &str, title: &str, judge: &str| {
        let mut command = work(&w, &main, &mission);
        command["title"] = json!(title);
        command["consumer"] = json!(judge);
        w.apply(key, "worker-a", command)["result"]["object"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let basis = |task: &str| thread(&w, task)["basis"].clone();
    let take = |key: &str, task: &str| {
        w.apply(
            key,
            "worker-a",
            json!({"operation":"take","task":task,"expected":basis(task)["task"]["expected"]}),
        )["result"]["key"]
            .clone()
    };
    for n in 1..=4 {
        let task = make(&format!("w-earlier-{n}"), "Earlier work", "worker-a");
        take(&format!("t-earlier-{n}"), &task);
    }
    let last = make("w-late", "Held beyond the shown turns", "worker-b");
    let sortie = take("t-late", &last);
    w.apply("r-late", "worker-a", json!({"operation":"report","task":last,"expected":basis(&last)["task"]["expected"],"sortie":sortie,"summary":"Delivered.","evidence":[{"reference":"fixture","observation":"Observed."}]}));
    let fresh = make("w-fresh", "Never taken", "worker-a");
    w.apply("offer", "worker-a", json!({"operation":"question","thread":last,"basis":basis(&last),"body":"Install it now?","options":[format!("Install {}", "a".repeat(40)),"Hold"],"respondent":"commander","affects":[{"kind":"task","id":fresh}],"supersedes":null}));
    let goal = || {
        let goals = w.show()["goals"].clone();
        let mut goals = goals.as_array().unwrap().iter();
        goals.find(|g| g["mission"] == mission).unwrap().clone()
    };
    let of = |goal: &Value, task: &str| {
        let mut work = goal["work"].as_array().unwrap().iter();
        work.find(|w| w["task"] == task).unwrap().clone()
    };
    let asked = goal();
    for task in [&last, &fresh] {
        assert_eq!(of(&asked, task)["undecided"], true);
        assert_eq!(of(&asked, task)["holder"]["who"], "commander");
    }
    w.apply("choose", "commander", json!({"operation":"answer","thread":last,"question":"offer","basis":basis(&last),"body":"Hold"}));
    w.apply(
        "hold",
        "worker-a",
        json!({"operation":"hold","thread":fresh,"seconds":600,"reason":"Wait for the gate"}),
    );
    let kept = goal();
    let shown = kept["pulse"]["turns"].as_array().unwrap();
    assert!(
        !shown
            .iter()
            .any(|t| t["task"] == last || t["task"] == fresh)
    );
    let rows = w.show()["home"]["blocked"].clone();
    for (task, who) in [(&last, json!("worker-b")), (&fresh, Value::Null)] {
        let mut rows = rows.as_array().unwrap().iter();
        let row = rows.find(|r| r["task"] == **task).unwrap();
        assert_eq!(
            (&row["state"], &row["who"]),
            (&json!("on_hold"), &who),
            "{row}"
        );
        assert_eq!(of(&kept, task)["held"], true);
        assert_eq!(of(&kept, task)["holder"]["who"], who);
        assert!(row["stopped"].as_str() > row["since"].as_str(), "{row}");
    }
}
