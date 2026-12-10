use super::*;

#[test]
fn partitions_fence_versions_and_prior_claims_and_preserve_history() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let initial = w.show();
    let message = initial["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "intent")
        .unwrap();
    let digest = message["source"]["snapshot"].clone();
    let length = message["body"].as_str().unwrap().len();
    let claim = json!({"operation":"partition","thread":main,"source":"intent","digest":digest,"previous":null,"spans":[{"start":0,"end":length,"kind":"unknown","reference":null,"reason":null}]});
    let mut gap = claim.clone();
    gap["spans"][0]["start"] = json!(1);
    w.reject("partition-gap", "worker-a", gap);
    let mut bad = claim.clone();
    bad["spans"][0]["kind"] = json!("work");
    bad["spans"][0]["reference"] = json!("nonexistent");
    w.reject("partition-foreign", "worker-a", bad);
    w.apply("partition-first", "worker-a", claim.clone());
    w.reject("partition-race", "worker-a", claim.clone());
    let mut revision = claim.clone();
    revision["previous"] = json!("partition-first");
    revision["spans"][0]["kind"] = json!("work");
    revision["spans"][0]["reference"] = json!(task);
    w.apply("partition-second", "worker-a", revision.clone());
    let view = w.show();
    assert_eq!(view["message_partitions"][0]["current"], false);
    assert_eq!(view["message_partitions"][1]["current"], true);
    w.apply(
        "partition-amend",
        "commander",
        json!({"operation":"amend","thread":main,"comment":"intent","body":"A corrected input"}),
    );
    w.reject("partition-stale", "worker-a", revision);
    let view = w.show();
    assert_eq!(view["message_partitions"][1]["current"], false);
    assert_eq!(view["message_partitions"][0]["spans"][0]["kind"], "unknown");
}

#[test]
fn partitions_reject_splitting_utf8_and_do_not_claim_image_coverage() {
    let w = Workspace::new();
    let main = start(&w);
    w.apply(
        "unicode-amend",
        "commander",
        json!({"operation":"amend","thread":main,"comment":"intent","body":"가나다"}),
    );
    let view = w.show();
    let message = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "intent")
        .unwrap();
    let mut claim = json!({"operation":"partition","thread":main,"source":"intent","digest":message["amended"]["digest"],"previous":null,"spans":[{"start":0,"end":1,"kind":"unknown","reference":null,"reason":null},{"start":1,"end":9,"kind":"unknown","reference":null,"reason":null}]});
    w.reject("split-character", "worker-a", claim.clone());
    claim["spans"] = json!([{"start":0,"end":9,"kind":"unknown","reference":null,"reason":null}]);
    w.apply("whole-unicode", "worker-a", claim);

    let token = fs::read_to_string(w.credential("commander")).unwrap();
    let mut response = ureq::post(format!("{}/api/images", w.endpoint))
        .header("authorization", format!("Bearer {token}"))
        .send(&b"\x89PNG\r\n\x1a\nfixture"[..])
        .unwrap();
    let image: Value = response.body_mut().read_json().unwrap();
    w.apply(
        "partition-image",
        "commander",
        json!({"operation":"comment","thread":main,"body":"picture", "images":[image["id"]]}),
    );
    let view = w.show();
    let message = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "partition-image")
        .unwrap();
    let image_claim = json!({"operation":"partition","thread":main,"source":"partition-image","digest":message["source"]["snapshot"],"previous":null,"spans":[{"start":0,"end":7,"kind":"unknown","reference":null,"reason":null}]});
    w.reject("partition-image-denied", "worker-a", image_claim);
}

#[test]
fn destination_amendment_stales_a_claim() {
    let w = Workspace::new();
    let main = start(&w);
    w.apply(
        "partition-answer",
        "worker-a",
        json!({"operation":"comment","thread":main,"body":"First answer"}),
    );
    let view = w.show();
    let message = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "intent")
        .unwrap();
    let claim = json!({"operation":"partition","thread":main,"source":"intent","digest":message["source"]["snapshot"],"previous":null,"spans":[{"start":0,"end":message["body"].as_str().unwrap().len(),"kind":"answered","reference":"partition-answer","reason":null}]});
    w.apply("answer-claim", "worker-a", claim);
    assert_eq!(w.show()["message_partitions"][0]["current"], true);
    w.apply("answer-edit", "worker-a", json!({"operation":"amend","thread":main,"comment":"partition-answer","body":"Changed answer"}));
    assert_eq!(w.show()["message_partitions"][0]["current"], false);
}

#[test]
fn partition_capacity_refuses_without_writing() {
    let w = Workspace::new();
    let main = start(&w);
    let view = w.show();
    let message = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "intent")
        .unwrap();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute("WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<4096) INSERT INTO workspace_partitions(id,thread,source,source_digest,previous,actor,recorded_at,spans,versions) SELECT 'fixture-'||i,?1,'intent','old',NULL,'worker-a','fixture','[]','[]' FROM n", [&main]).unwrap();
    let claim = json!({"operation":"partition","thread":main,"source":"intent","digest":message["source"]["snapshot"],"previous":"fixture-4096","spans":[{"start":0,"end":message["body"].as_str().unwrap().len(),"kind":"unknown","reference":null,"reason":null}]});
    w.reject("capacity-denied", "worker-a", claim);
    assert_eq!(
        db.query_row("SELECT count(*) FROM workspace_partitions", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        4096
    );
}

#[test]
fn work_claim_survives_take_and_report_but_not_revised_requirements() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let view = w.show();
    let message = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "intent")
        .unwrap();
    let claim = json!({"operation":"partition","thread":main,"source":"intent","digest":message["source"]["snapshot"],"previous":null,"spans":[{"start":0,"end":message["body"].as_str().unwrap().len(),"kind":"work","reference":task,"reason":null}]});
    w.apply("work-claim", "worker-a", claim);
    let picked = w.apply("work-pickup", "worker-a", json!({"operation":"take","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"]}));
    assert_eq!(w.show()["message_partitions"][0]["current"], true);
    w.apply("work-report", "worker-a", json!({"operation":"report","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"],"sortie":picked["result"]["key"],"summary":"Done", "evidence":[{"reference":"fixture","observation":"Observed"}]}));
    assert_eq!(w.show()["message_partitions"][0]["current"], true);
    w.apply("work-revise", "worker-a", json!({"operation":"revise","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"],"title":"Changed","requirements":"New work","consumer":"worker-b","reason":"Requirements changed"}));
    assert_eq!(w.show()["message_partitions"][0]["current"], false);
}

#[test]
fn promise_claim_survives_fulfillment_but_not_edited_promise_text() {
    let w = Workspace::new();
    let main = start(&w);
    w.apply("partition-promise", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will verify it.","deadline":"2027-01-01T00:00:00Z"}));
    let view = w.show();
    let message = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "intent")
        .unwrap();
    let claim = json!({"operation":"partition","thread":main,"source":"intent","digest":message["source"]["snapshot"],"previous":null,"spans":[{"start":0,"end":message["body"].as_str().unwrap().len(),"kind":"promise","reference":"partition-promise","reason":null}]});
    w.apply("promise-claim", "worker-a", claim);
    w.apply("promise-fulfill", "worker-a", json!({"operation":"resolve_promise","thread":main,"promise":"partition-promise","evidence":"0123456789abcdef0123456789abcdef01234567","reason":null}));
    assert_eq!(w.show()["message_partitions"][0]["current"], true);
    w.apply("promise-edit", "worker-a", json!({"operation":"amend","thread":main,"comment":"partition-promise","body":"I will verify the updated journey."}));
    assert_eq!(w.show()["message_partitions"][0]["current"], false);
}
