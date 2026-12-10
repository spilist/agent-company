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
