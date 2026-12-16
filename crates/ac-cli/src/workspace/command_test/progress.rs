use super::*;

fn publications(w: &Workspace) -> Vec<Value> {
    w.show()["wiki"]["publications"].as_array().unwrap().clone()
}

#[test]
fn a_decision_made_while_the_task_runs_is_knowledge_in_progress_until_acceptance_settles_it() {
    let w = Workspace::new();
    w.open();
    w.apply(
        "pickup",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );

    w.apply("early", "worker-a", w.proposal("Decided so far", None));
    assert_eq!(
        w.show()["wiki"]["proposals"][0]["status"]
            .as_str()
            .unwrap()
            .split(" · ")
            .next(),
        Some("In progress")
    );
    w.reject("self-publish", "worker-a", w.publish("early"));
    w.apply("early-publication", "commander", w.publish("early"));
    let kept = publications(&w);
    assert_eq!(kept[0]["state"], "published");
    assert_eq!(kept[0]["status"], "In progress · Current · verified");
    assert!(
        std::fs::read_to_string(w.store.join(kept[0]["path"].as_str().unwrap()))
            .unwrap()
            .contains("\"standing\": \"progress\"")
    );

    w.apply(
        "later",
        "commander",
        json!({"operation":"comment","thread":"ws-request-task","body":"Not like that."}),
    );
    let uncovered = publications(&w);
    assert_eq!(uncovered[0]["current"], false);
    assert_eq!(
        uncovered[0]["status"],
        "In progress · Outdated · input or evidence changed"
    );

    w.apply(
        "stale",
        "worker-a",
        w.proposal("Decided later", Some("early-publication")),
    );
    w.read_message("worker-a", "later", "Not like that.");
    w.apply("report","worker-a",json!({"operation":"report","task":"ws-request-task","expected":w.basis(),"sortie":"ws-pickup","summary":"Done.","evidence":[{"reference":"fixture","observation":"Checked."}]}));
    w.reject("reported", "commander", w.publish("stale"));
    w.apply("accepted","commander",json!({"operation":"assess","task":"ws-request-task","expected":w.basis(),"report":"ws-report","verdict":"accept","summary":"Fine.","evidence":[{"reference":"fixture","observation":"Counterexample: Source omitted.\nRuled out by reading the preserved message."}]}));
    w.reject("accepted-late", "commander", w.publish("stale"));

    w.apply(
        "final",
        "worker-a",
        w.proposal("Settled result", Some("early-publication")),
    );
    assert_eq!(
        w.show()["wiki"]["proposals"][2]["status"],
        "Ready for adoption"
    );
    w.apply("final-publication", "commander", w.publish("final"));
    let settled = publications(&w);
    assert_eq!(settled[1]["status"], "Current · verified");
    assert_eq!(settled[0]["head"], false);
    assert!(
        settled[0]["status"]
            .as_str()
            .unwrap()
            .starts_with("In progress · ")
    );
}

#[test]
fn only_an_explicit_proposal_reference_opens_a_wiki_follow_up() {
    let w = Workspace::new();
    let original = w.apply("original", "commander", json!({"operation":"discuss","target":{"kind":"document","id":"authority-source","reference":"docs/Development.md","version":"v1","anchor":"Preserve original intent"},"body":"Review this document.","session":"worker-a"}))["result"]["thread"].as_str().unwrap().to_owned();
    grant(
        &w,
        "delegation",
        json!(["create", "publish"]),
        json!({"kind":"company"}),
    );
    w.apply("wiki-source", "worker-a", proposal(&w, &original, 0));
    let mention = discuss(&w, "mention", "commander", "authority-source");
    w.apply("text", "commander", json!({"operation":"comment","thread":mention,"body":"Wiki follow-up from proposal wiki-source"}));
    assert_eq!(w.show()["wiki"]["proposals"][0]["raised"], json!([]));
    let mut cmd = json!({"operation":"discuss","target":{"kind":"main"},"body":"What changed?","follow_up":"wiki-source"});
    w.reject("wrong", "commander", cmd.clone());
    cmd["target"] = w.show()["threads"][0]["target"].clone();
    let linked = w.apply("linked", "commander", cmd.clone());
    cmd["session"] = json!("worker-a");
    let second = w.apply("another", "commander", cmd);
    let view = w.show();
    let raised = &view["wiki"]["proposals"][0]["raised"];
    assert_eq!(raised.as_array().unwrap().len(), 2);
    assert_eq!(raised[0]["thread"], linked["result"]["thread"]);
    assert_eq!(raised[1]["thread"], second["result"]["thread"]);
    let key = fs::read_to_string(w.credential("commander")).unwrap();
    let selected: Value = ureq::get(format!("{}/api/state?session=worker-a", w.endpoint))
        .header("authorization", format!("Bearer {}", key.trim()))
        .call()
        .unwrap()
        .body_mut()
        .read_json()
        .unwrap();
    assert_eq!(
        selected["wiki"]["proposals"][0]["raised"],
        json!([raised[1]])
    );
}
