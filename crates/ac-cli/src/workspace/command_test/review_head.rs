//! Reviews bound to the head they read, the report card status computed from them, and who
//! settles their findings.
use super::{Workspace, basis, discuss, grant, proposal, publish, review};
use serde_json::{Value, json};

/// A message that keeps a reviewer's delivered result; its ID is the review's receipt.
fn keep_result(w: &Workspace, thread: &str, id: &str) {
    w.apply(
        id,
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"The reviewer's delivered result, kept verbatim."}),
    );
}
fn bound(w: &Workspace, thread: &str, proposal: &str, context: &str, commit: &str) -> Value {
    let mut r = review(w, thread, proposal, context, context);
    r["review"]["commit"] = json!(commit);
    r["review"]["receipt"] = json!(format!("kept-{context}"));
    r
}
fn card(w: &Workspace, report: &str) -> Value {
    w.show()["wiki"]["report_reviews"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["report"] == report)
        .cloned()
        .unwrap_or(Value::Null)
}

#[test]
fn review_bound_to_head_refuses_inherited_approval() {
    let w = Workspace::new();
    discuss(&w, "original", "commander", "review-bound-fixture");
    grant(
        &w,
        "delegation",
        json!(["create", "work", "assess", "publish"]),
        json!({"kind":"company"}),
    );
    let receipt = w.apply("delegated-task","worker-a",json!({"operation":"open","title":"Head bound review","body":"I will review the exact head.","requirements":"Preserve exact head binding.","session":null,"consumer":"worker-a"}));
    let task = receipt["result"]["object"].as_str().unwrap();
    let expected = basis(&w, task)["task"]["expected"].clone();
    let pickup = w.apply(
        "delegated-pickup",
        "worker-a",
        json!({"operation":"take","task":task,"expected":expected}),
    );
    let sortie = pickup["result"]["key"].as_str().unwrap();
    let expected = basis(&w, task)["task"]["expected"].clone();
    let (head_a, head_b) = ("1".repeat(40), "2".repeat(40));
    w.apply("report-a","worker-a",json!({"operation":"report","task":task,"expected":expected,"sortie":sortie,"summary":"The fixture is at head A.","commit":head_a,"evidence":[{"reference":"fixture","observation":"Inspected head A."}]}));
    w.apply("task-proposal", "worker-a", proposal(&w, task, 2));
    let mut bound = review(&w, task, "task-proposal", "fresh-intent", "intent");
    bound["review"]["commit"] = json!(head_a);
    bound["review"]["receipt"] = json!("review-A");
    let review_receipt = w.apply("intent-review", "worker-a", bound);
    assert_eq!(review_receipt["result"]["eligible"], true);
    let mut padded = review(&w, task, "task-proposal", "padded", "state ownership");
    padded["review"]["commit"] = json!(head_a);
    padded["review"]["receipt"] = json!("\t review-A\u{2003}");
    w.reject("padded", "worker-a", padded);
    let mut bound2 = review(&w, task, "task-proposal", "fresh-state", "state ownership");
    bound2["review"]["commit"] = json!(head_a);
    bound2["review"]["receipt"] = json!("\t review-A2");

    w.apply("a-state-review", "worker-a", bound2);
    // Model historical rows written before receipt uniqueness was enforced.
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let report = w.show()["journal"]["tasks"][0]["latest_report"]
        .as_str()
        .unwrap()
        .to_owned();
    let uncovered = || {
        assert_eq!(card(&w, &report)["status"], "unknown");
        assert_eq!(w.show()["wiki"]["proposals"][0]["review_ready"], false);
    };
    let set_original = |original_head: &str| {
        db.execute("UPDATE workspace_reviews SET document=json_set(document,'$.commit',?1,'$.receipt',?2) WHERE id='intent-review'", [original_head, "\t review-A2\u{2003}"]).unwrap();
    };
    set_original(&head_a);
    uncovered();
    // Even a duplicate whose original names another commit cannot supply a second lens.
    set_original(&head_b);
    let mut independent = review(&w, task, "task-proposal", "independent", "intent");
    independent["review"]["commit"] = json!(head_a);
    independent["review"]["receipt"] = json!("review-independent");
    w.apply("independent", "worker-a", independent);
    uncovered();
    set_original(&head_a);
    uncovered();
    let mut replacement = review(&w, task, "task-proposal", "replacement", "state ownership");
    replacement["review"]["commit"] = json!(head_a);
    replacement["review"]["receipt"] = json!("review-A2");
    w.reject("legacy-reuse", "worker-a", replacement.clone());
    replacement["review"]["receipt"] = json!("review-A3");
    assert_eq!(
        w.apply("replacement", "worker-a", replacement)["result"]["ready"],
        true
    );
    assert_eq!(card(&w, &report)["status"], "pass");
    assert_eq!(card(&w, &report)["receipt"], "review-A2");
    w.apply(
        "task-adoption",
        "worker-a",
        publish(&w, task, "task-proposal"),
    );
    assert_eq!(w.show()["journal"]["tasks"].as_array().unwrap().len(), 1);
    // A new head retires the old review even on a fresh proposal: old commit is refused.
    let expected = basis(&w, task)["task"]["expected"].clone();
    w.apply("report-b","worker-a",json!({"operation":"report","task":task,"expected":expected,"sortie":sortie,"summary":"Rebuilt at head B.","commit":head_b,"evidence":[{"reference":"fixture","observation":"Inspected head B."}]}));
    assert_eq!(
        w.show()["wiki"]["proposals"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == "task-proposal")
            .unwrap()["review_ready"],
        false
    );
    w.apply("task-proposal-b", "worker-a", proposal(&w, task, 2));
    let mut stale = review(&w, task, "task-proposal-b", "stale-intent", "intent");
    stale["review"]["commit"] = json!(head_a);
    stale["review"]["receipt"] = json!("review-A3");
    w.reject("stale-head-review", "worker-a", stale);

    let submit = |id, context, lens, receipt: Option<&str>| {
        let mut r = review(&w, task, "task-proposal-b", context, lens);
        r["review"]["commit"] = json!(head_b);
        if let Some(id) = receipt {
            r["review"]["receipt"] = json!(id);
        }
        w.apply(id, "worker-a", r)
    };
    // Supply the other lens first so the required count cannot mask a missing receipt.
    submit(
        "fresh-b-review",
        "fresh-b2",
        "state ownership",
        Some("review-B"),
    );
    let nr = submit("no-receipt-review", "fresh-b1", "intent", None);
    assert_eq!(nr["result"]["eligible"], false);
    let adopt = || publish(&w, task, "task-proposal-b");
    w.reject("no-receipt-adoption", "worker-a", adopt());
    submit("fresh-b-review-2", "fresh-b3", "intent", Some("review-B2"));
    w.apply("task-adoption-b", "worker-a", adopt());
}

/// Reviews delivered before the report name the candidate head they read; they count on the card
/// only once a report names that head, a superseded head is refused, a receipt must be a kept
/// message, the proposal's author settles findings without the publish grant, and the card never
/// turns an unresolved finding, a delivered block, a deferral or a missing perspective into a pass.
#[test]
fn reviews_before_the_report_bind_to_the_head_it_names() {
    let w = Workspace::new();
    discuss(&w, "original", "commander", "pre-report-review");
    grant(
        &w,
        "delegation",
        json!(["create", "work", "assess"]),
        json!({"kind":"company"}),
    );
    let receipt = w.apply("pre-task","worker-a",json!({"operation":"open","title":"Pre-report review","body":"I will review before reporting.","requirements":"Bind reviews to the reported head.","session":null,"consumer":"worker-a"}));
    let task = receipt["result"]["object"].as_str().unwrap();
    let expected = basis(&w, task)["task"]["expected"].clone();
    let sortie = w.apply(
        "pre-take",
        "worker-a",
        json!({"operation":"take","task":task,"expected":expected}),
    )["result"]["key"]
        .as_str()
        .unwrap()
        .to_owned();
    let latest_report = || {
        w.show()["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == task)
            .unwrap()["latest_report"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let (head_x, head_y) = ("3".repeat(40), "4".repeat(40));
    for context in [
        "intent",
        "state",
        "block",
        "second",
        "defer",
        "late",
        "plan",
        "planfinding",
        "gitless",
    ] {
        keep_result(&w, task, &format!("kept-{context}"));
    }
    w.apply("plan", "worker-a", proposal(&w, task, 2));
    // A plan review names no head; candidate reviews name the head they read before any report.
    let mut plan = review(&w, task, "plan", "plan", "plan");
    plan["review"]["receipt"] = json!("kept-plan");
    w.apply("plan-review", "worker-a", plan);
    let first = w.apply(
        "intent-x",
        "worker-a",
        bound(&w, task, "plan", "intent", &head_x),
    );
    assert_eq!(first["result"]["eligible"], false);
    // A receipt may point outside the conversation, which the proposal's coverage froze.
    let mut outside = bound(&w, task, "plan", "outside", &head_x);
    outside["review"]["receipt"] = json!("https://reviews.invalid/outside");
    w.apply("outside-x", "worker-a", outside);
    // One kept result backs one review only: a summary cannot stand for two perspectives.
    let mut shared = bound(&w, task, "plan", "state", &head_x);
    shared["review"]["receipt"] = json!("kept-intent");
    w.reject("shared-receipt", "worker-a", shared);
    // A block that names no finding could never be settled, so it is refused.
    let mut bare = bound(&w, task, "plan", "state", &head_x);
    bare["review"]["verdict"] = json!("block");
    w.reject("bare-block", "worker-a", bare);
    w.apply(
        "state-x",
        "worker-a",
        bound(&w, task, "plan", "state", &head_x),
    );
    assert!(card(&w, "anything").is_null());
    let expected = basis(&w, task)["task"]["expected"].clone();
    w.apply("report-x","worker-a",json!({"operation":"report","task":task,"expected":expected,"sortie":sortie,"summary":"Reported head X.","commit":head_x,"evidence":[{"reference":"fixture","observation":"Inspected head X."}]}));
    let report_x = latest_report();
    assert_eq!(card(&w, &report_x)["status"], "pass");
    assert_eq!(card(&w, &report_x)["receipt"], "kept-intent");
    // A delivered block at the same head blocks the card until its finding is settled with evidence.
    let mut block = bound(&w, task, "plan", "block", &head_x);
    block["review"]["verdict"] = json!("block");
    block["review"]["findings"] = json!([{"id":"order","description":"The recovery order is unobserved.","evidence":[{"reference":"fixture","observation":"Not observed."}]}]);
    w.apply("block-x", "worker-a", block);
    assert_eq!(card(&w, &report_x)["status"], "blocked");
    let settle = |resolution: Value| json!({"operation":"dispose","thread":task,"review":"block-x","dispositions":[{"finding":"order","decision":"act_before_ship","reason":"Observe the order before shipping.","resolution":resolution}]});
    w.reject("stranger-settles", "worker-b", settle(json!([])));
    w.apply("author-promises", "worker-a", settle(json!([])));
    assert_eq!(card(&w, &report_x)["status"], "blocked");
    w.apply(
        "author-settles",
        "worker-a",
        settle(json!([{"reference":"fixture rerun","observation":"Observed the order."}])),
    );
    assert_eq!(card(&w, &report_x)["status"], "overruled");
    // A publisher who is not the author still settles findings.
    w.apply("publisher","commander",json!({"operation":"grant","session":"worker-b","scope":{"kind":"company"},"capabilities":["publish"],"source":w.show()["comments"][0]["source"],"reason":"The preserved original authorizes this fixture scope."}));
    w.apply(
        "publisher-settles",
        "worker-b",
        settle(json!([{"reference":"fixture rerun","observation":"Observed the order again."}])),
    );
    // A new head: the earlier reviews do not count for it, and its superseded head is refused.
    let expected = basis(&w, task)["task"]["expected"].clone();
    w.apply("report-y","worker-a",json!({"operation":"report","task":task,"expected":expected,"sortie":sortie,"summary":"Reported head Y.","commit":head_y,"evidence":[{"reference":"fixture","observation":"Inspected head Y."}]}));
    let report_y = latest_report();
    assert_eq!(card(&w, &report_y)["status"], "unknown");
    assert_eq!(card(&w, &report_x)["status"], "overruled");
    w.reject(
        "late-x",
        "worker-a",
        bound(&w, task, "plan", "late", &head_x),
    );
    let mut unnamed = review(&w, task, "plan", "late", "late");
    unnamed["review"]["receipt"] = json!("kept-late");
    w.apply("late-unnamed", "worker-a", unnamed);
    // A deferral and a single perspective at Y are not a pass.
    let mut defer = bound(&w, task, "plan", "defer", &head_y);
    defer["review"]["verdict"] = json!("defer");
    w.apply("defer-y", "worker-a", defer);
    w.apply(
        "second-y",
        "worker-a",
        bound(&w, task, "plan", "second", &head_y),
    );
    assert_eq!(card(&w, &report_y)["status"], "unknown");
    // A finding left unresolved on the plan, which names no head, blocks the reported head's card.
    let mut planned = review(&w, task, "plan", "planfinding", "planfinding");
    planned["review"]["receipt"] = json!("kept-planfinding");
    planned["review"]["findings"] = json!([{"id":"scope","description":"The plan omits a case.","evidence":[{"reference":"fixture","observation":"Case missing."}]}]);
    w.apply("plan-finding", "worker-a", planned);
    assert_eq!(card(&w, &report_y)["status"], "blocked");
    w.apply("plan-settled","worker-a",json!({"operation":"dispose","thread":task,"review":"plan-finding","dispositions":[{"finding":"scope","decision":"act_before_ship","reason":"Cover the case.","resolution":[{"reference":"head Y","observation":"The case is covered at head Y."}]}]}));
    assert_eq!(card(&w, &report_y)["status"], "unknown");
    // A later report without a commit falls back to the head its proposal's basis report named.
    w.apply("after-y", "worker-a", proposal(&w, task, 2));
    let expected = basis(&w, task)["task"]["expected"].clone();
    w.apply("report-z","worker-a",json!({"operation":"report","task":task,"expected":expected,"sortie":sortie,"summary":"Reported a document-only change.","commit":null,"evidence":[{"reference":"fixture","observation":"No commit."}]}));
    w.reject(
        "gitless-plan",
        "worker-a",
        bound(&w, task, "plan", "gitless", &head_y),
    );
    w.apply(
        "gitless-after-y",
        "worker-a",
        bound(&w, task, "after-y", "gitless", &head_y),
    );
}

/// Each conversation reads the reported head of its own task even when the projection shares one
/// task document per conversation target, so no constant or swapped task mapping keeps both ready.
#[test]
fn each_conversation_judges_reviews_against_its_own_tasks_head() {
    let w = Workspace::new();
    discuss(&w, "original", "commander", "two-task-review");
    grant(
        &w,
        "delegation",
        json!(["create", "work", "assess"]),
        json!({"kind":"company"}),
    );
    let report = |name: &str, head: &str| {
        let receipt = w.apply(&format!("{name}-task"),"worker-a",json!({"operation":"open","title":format!("Task {name}"),"body":"I will report a head.","requirements":"Bind reviews to this task's head.","session":null,"consumer":"worker-a"}));
        let task = receipt["result"]["object"].as_str().unwrap().to_owned();
        let expected = basis(&w, &task)["task"]["expected"].clone();
        let sortie = w.apply(
            &format!("{name}-take"),
            "worker-a",
            json!({"operation":"take","task":task,"expected":expected}),
        )["result"]["key"]
            .clone();
        let expected = basis(&w, &task)["task"]["expected"].clone();
        w.apply(&format!("{name}-report"),"worker-a",json!({"operation":"report","task":task,"expected":expected,"sortie":sortie,"summary":"Reported.","commit":head,"evidence":[{"reference":"fixture","observation":"Inspected."}]}));
        task
    };
    let tasks = [("a", "5".repeat(40)), ("b", "6".repeat(40))]
        .map(|(name, head)| (name, report(name, &head), head));
    for (name, task, head) in &tasks {
        let id = format!("{name}-proposal");
        w.apply(&id, "worker-a", proposal(&w, task, 2));
        for lens in ["intent", "state"] {
            w.apply(
                &format!("{name}-{lens}"),
                "worker-a",
                bound(&w, task, &id, &format!("{name}-{lens}"), head),
            );
        }
    }
    let ready: Vec<_> = w.show()["wiki"]["proposals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["id"].clone(), p["review_ready"].clone()))
        .collect();
    assert_eq!(
        ready,
        [
            (json!("a-proposal"), json!(true)),
            (json!("b-proposal"), json!(true))
        ]
    );
}
