use super::Workspace;
use super::delegation::basis;
use serde_json::{Value, json};

fn accepted(w: &Workspace) -> Value {
    w.open();
    let task = "ws-request-task";
    w.apply(
        "pickup",
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis()}),
    );
    w.apply("report", "worker-a", json!({"operation":"report","task":task,"expected":w.basis(),"sortie":"ws-pickup","summary":"Recovered the original.","evidence":[{"reference":"fixture","observation":"Compared bytes after restart."}]}));
    let assess = json!({"operation":"assess","task":task,"expected":w.basis(),"report":"ws-report","verdict":"accept","summary":"Accepted.","evidence":[{"reference":"fixture","observation":"Counterexample: Text lost on restart.\nRuled out by reading the same bytes after restart."}]});
    w.apply("accepted", "commander", assess.clone());
    assess
}

#[test]
fn accept_creates_one_wiki_obligation_and_publish_clears_it() {
    let w = Workspace::new();
    let task = "ws-request-task";
    let assess = accepted(&w);
    let first = w.apply("accepted", "commander", assess.clone());
    let replay = w.apply("accepted", "commander", assess);
    assert_eq!(first, replay);
    let view = w.show();
    let owed: Vec<&Value> = view["wiki"]["owed"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["thread"] == task)
        .collect();
    assert_eq!(
        owed.len(),
        1,
        "one accept creates one obligation: {}",
        view["wiki"]["owed"]
    );
    assert_eq!(owed[0]["owner"], "commander");
    assert_eq!(owed[0]["needs_new_proposal"], true);
    assert!(owed[0]["label"].as_str().unwrap().contains("commander"));
    // question + answer so Decisions Made is non-empty
    let qbasis = basis(&w, task);
    w.apply("ask", "commander", json!({"operation":"question","thread":task,"basis":qbasis,"body":"Which bytes survived restart?\n\nAnswered: a label in the question","options":[],"respondent":"worker-a","supersedes":null,"affects":[]}));
    let abasis = basis(&w, task);
    w.apply("answer", "worker-a", json!({"operation":"answer","thread":task,"basis":abasis,"question":"ask","body":"Fresh bytes match the original."}));
    assert_eq!(
        w.show()["wiki"]["decisions_made"].as_array().unwrap().len(),
        1
    );
    w.apply("proposal", "worker-a", json!({"operation":"propose","thread":task,"basis":basis(&w, task),"title":"Conclusion","markdown":"The conclusion survives restart.\n\n## Decisions Made\n\nstub without answers","critique":{"required":0,"reason":"Routine fixture conclusion","exception":null}}));
    let after_propose = w.show();
    let owed2: Vec<&Value> = after_propose["wiki"]["owed"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["thread"] == task)
        .collect();
    assert_eq!(owed2.len(), 1, "still owed until publish");
    assert_eq!(
        owed2[0]["needs_new_proposal"], false,
        "current proposal hides the action"
    );
    let stored = &after_propose["wiki"]["proposals"][0];
    assert!(
        stored["content"]
            .as_str()
            .unwrap()
            .contains("## Decisions Made"),
        "stored content has the section"
    );
    assert!(
        !stored["content"]
            .as_str()
            .unwrap()
            .contains("stub without answers"),
        "an author stub is replaced, not trusted"
    );
    assert!(
        stored["content"].as_str().unwrap().contains("ask"),
        "stored content names the question"
    );
    assert!(
        stored["content"].as_str().unwrap().contains("answer"),
        "stored content names the answer"
    );
    assert!(
        stored["content"].as_str().unwrap().contains("Fresh bytes"),
        "stored content carries the answer text"
    );
    assert_eq!(stored["decisions"].as_array().unwrap().len(), 1);
    // grant publish and adopt
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("grant-publish", "commander", json!({"operation":"grant","session":"worker-a","scope":{"kind":"company"},"capabilities":["publish"],"source":source,"reason":"Fixture publish authority"}));
    let digest = stored["digest"].clone();
    w.apply(
        "adoption",
        "worker-a",
        json!({"operation":"publish","thread":task,"proposal":"proposal","digest":digest}),
    );
    let after_publish = w.show();
    assert!(
        after_publish["wiki"]["owed"]
            .as_array()
            .unwrap()
            .iter()
            .all(|o| o["thread"] != task),
        "publish clears the obligation"
    );
    assert_eq!(after_publish["wiki"]["publications"][0]["current"], true);
    let page = &after_publish["wiki"]["publications"][0];
    assert!(!page["html"].as_str().unwrap().contains("Decisions Made"));
    assert_eq!(page["decisions"], stored["decisions"]);
    assert_eq!(
        page["decisions"][0]["question_body"],
        "Which bytes survived restart?\n\nAnswered: a label in the question"
    );
    w.apply(
        "edit",
        "commander",
        json!({"operation":"amend","thread":task,"comment":"ask","body":"Which later version?"}),
    );
    w.apply("later", "commander", json!({"operation":"question","thread":task,"basis":basis(&w, task),"body":"What changed?","options":[],"respondent":"worker-a","affects":[],"about":{"kind":"wiki","id":"adoption"}}));
    w.apply("second", "worker-a", json!({"operation":"answer","thread":task,"basis":basis(&w, task),"question":"later","body":"New evidence."}));
    let now = w.show();
    assert_eq!(now["wiki"]["decisions_made"].as_array().unwrap().len(), 2);
    assert_eq!(
        now["wiki"]["publications"][0]["decisions"],
        page["decisions"]
    );
    assert_eq!(now["questions"][1]["about"]["id"], "adoption");
}

#[test]
fn dismiss_clears_the_wiki_obligation_without_publication() {
    let w = Workspace::new();
    let task = "ws-request-task";
    accepted(&w);
    assert_eq!(
        w.show()["wiki"]["owed"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["thread"] == task)
            .count(),
        1
    );
    w.apply(
        "dismiss",
        "commander",
        json!({"operation":"dismiss","thread":task,"reason":"No wiki needed for this fix."}),
    );
    let view = w.show();
    assert!(
        view["wiki"]["owed"]
            .as_array()
            .unwrap()
            .iter()
            .all(|o| o["thread"] != task),
        "dismissed is not owed"
    );
}
