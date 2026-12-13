//! The reservation reply guards a peer's own CLI choice against a missing model route.
use super::*;

#[test]
fn an_old_peer_is_never_left_to_choose_opencode() {
    let w = controller(&["peer-b"], &[]);
    switch(&w, "on", true, &[], 0);
    let at = time();
    let reading = |extra: Value| {
        let mut r = json!({"profile":"recognized","observer":true,"configured":true,
            "quota":{"updated_at":at,"positive":true,"reset_at":null}});
        for (k, v) in extra.as_object().into_iter().flatten() {
            r[k] = v.clone();
        }
        r
    };
    // An older peer: Codex fits, and OpenCode reports a positive Go balance but no free route.
    let mut old = reserve("peer-b");
    old["survey"]["agents"]["opencode"] = reading(json!({}));
    let reply = answer(&w, "peer-b", old.clone());
    assert_eq!(reply["act"], "reserved", "{reply}");
    let skips = |reply: &Value| reply["skip"].as_array().unwrap().iter().any(|s| s == "opencode");
    assert!(skips(&reply), "the peer's own rotation must not reach its Kimi default: {reply}");
    // A lost reply asked again carries the same guard.
    let again = answer(&w, "peer-b", old);
    assert_eq!((again["name"].clone(), skips(&again)), (reply["name"].clone(), true));
    // A free route on another CLI opens nothing: only OpenCode has one.
    let mut forged = reserve("peer-b");
    forged["survey"]["agents"]["codex"]["free"] = json!(true);
    forged["survey"]["agents"]["codex"]["quota"]["positive"] = json!(false);
    forged["survey"]["agents"]["opencode"] = reading(json!({"free":true}));
    let current = answer(&w, "peer-b", forged);
    assert_eq!(current["name"], reply["name"]);
    assert!(!skips(&current), "a peer reporting the free route may choose OpenCode: {current}");
}

