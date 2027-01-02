use super::{changed, same};
use crate::threads::{generated::COMMAND_DESCRIPTIONS, types::Request};
use serde_json::{Value, json};

/// A question with every optional field set, encoded as `apply` encodes the typed request.
fn question() -> Value {
    let request: Request = serde_json::from_value(json!({"key":"k","actor":"worker-a","command":{
        "operation":"question","thread":"t","body":"Proceed?","options":["Yes","No"],
        "basis":{"context_revision":1,"coverage":{"last_message":"m","count":1,"digest":"d"},
            "previous":null,"task":null,"mission_revision":null},
        "respondent":"commander","affects":[{"kind":"task","id":"task"}],"supersedes":"stale",
        "about":{"kind":"thread","id":"t"},"grounds":"Because","images":["image"],
        "evidence_html":"<p>page</p>",
        "tailscale":{"kind":"setup","source":"tag:grokbot","service":"svc:ac","port":10000}}}))
    .unwrap();
    serde_json::from_str(&serde_json::to_string(&request).unwrap()).unwrap()
}

fn replays(stored: &Value, retry: &Value) -> bool {
    same(&stored.to_string(), &retry.to_string())
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| name.to_string()).collect()
}

/// Every field the question command declares is toggled, emptied and filled, so a field the
/// adapter fails to name lets a changed decision replay here; only what the retry read again may
/// differ.
#[test]
fn a_question_retry_replays_only_when_what_it_read_changed() {
    let stored = question();
    let commands: Vec<Value> = serde_json::from_str(COMMAND_DESCRIPTIONS).unwrap();
    let declared = &commands
        .iter()
        .find(|c| c["operation"] == "question")
        .unwrap()["fields"];
    let mut fields: Vec<String> = stored["command"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    let mut expected: Vec<String> = declared.as_object().unwrap().keys().cloned().collect();
    expected.push("operation".into());
    fields.sort();
    expected.sort();
    assert_eq!(fields, expected, "the fixture encodes every declared field");
    for field in &fields {
        let read = field == "basis" || field == "supersedes";
        let mut other = stored.clone();
        other["command"][field] = match &stored["command"][field] {
            Value::String(text) => json!(format!("{text}!")),
            _ => json!("changed"),
        };
        assert_eq!(
            changed(&stored, &other),
            Some((vec![], vec![field.clone()]))
        );
        assert_eq!(replays(&stored, &other), read, "changing {field}");
        let mut absent = stored.clone();
        absent["command"].as_object_mut().unwrap().remove(field);
        assert_eq!(replays(&stored, &absent), read, "removing {field}");
        assert_eq!(replays(&absent, &stored), read, "adding {field}");
        let mut null = stored.clone();
        null["command"][field] = Value::Null;
        assert_eq!(replays(&absent, &null), read, "null against absent {field}");
        let mut empty = stored.clone();
        empty["command"][field] = json!([]);
        assert_eq!(replays(&stored, &empty), read, "emptying {field}");
        assert_eq!(replays(&empty, &stored), read, "filling {field}");
    }
    let mut moved = stored.clone();
    moved["command"]["basis"]["coverage"]["count"] = json!(2);
    moved["command"]["supersedes"] = Value::Null;
    assert!(replays(&stored, &moved));
    moved["command"]["options"] = json!(["Yes"]);
    moved["command"]["about"]["id"] = json!("u");
    let command = names(&["about", "basis", "options", "supersedes"]);
    assert_eq!(changed(&stored, &moved), Some((vec![], command)));
    assert!(!replays(&stored, &moved));
    for (field, value) in [("actor", json!("worker-b")), ("acting", json!("worker-a"))] {
        let mut other = stored.clone();
        other[field] = value;
        assert_eq!(changed(&stored, &other), Some((names(&[field]), vec![])));
        assert!(!replays(&stored, &other), "changing {field}");
    }
}

#[test]
fn a_stand_in_open_work_retry_rereads_only_the_basis() {
    let request: Request = serde_json::from_value(json!({"key":"k","actor":"grok","command":{
        "operation":"work","thread":"t",
        "basis":{"context_revision":1,"coverage":{"last_message":"m","count":1,"digest":"d"},
            "previous":null,"task":null,"mission_revision":null},
        "mission":"m","mission_revision":1,"title":"Work","requirements":"1. Counterexample: x",
        "consumer":"worker-b","session":null,"repository":null,
        "in_reply_to":"words","wake_key":"wake-1"}}))
    .unwrap();
    let stored: Value = serde_json::from_str(&serde_json::to_string(&request).unwrap()).unwrap();
    let mut moved = stored.clone();
    moved["command"]["basis"]["coverage"]["count"] = json!(2);
    moved["command"]["basis"]["coverage"]["digest"] = json!("later");
    assert!(replays(&stored, &moved));
    for field in [
        "title",
        "requirements",
        "mission",
        "mission_revision",
        "consumer",
        "in_reply_to",
        "wake_key",
    ] {
        let mut changed = stored.clone();
        changed["command"][field] = match &stored["command"][field] {
            Value::String(text) => json!(format!("{text}!")),
            _ => json!("changed"),
        };
        assert!(!replays(&stored, &changed), "changing {field}");
    }
    let mut ordinary = stored.clone();
    ordinary["command"]
        .as_object_mut()
        .unwrap()
        .remove("wake_key");
    ordinary["command"]
        .as_object_mut()
        .unwrap()
        .remove("in_reply_to");
    assert!(!replays(&ordinary, &moved));
}

/// Any other operation replays only its identical bytes, as before, and an unreadable stored
/// row is a different request.
#[test]
fn other_requests_and_unreadable_rows_replay_only_identical_bytes() {
    let proposal = json!({"key":"k","actor":"worker-a","command":{"operation":"propose","basis":{"context_revision":1}}});
    let text = proposal.to_string();
    assert!(same(&text, &text));
    let mut moved = proposal.clone();
    moved["command"]["basis"]["context_revision"] = json!(2);
    assert!(!same(&text, &moved.to_string()));
    let reordered = r#"{"command":{"basis":{"context_revision":1},"operation":"propose"},"actor":"worker-a","key":"k"}"#;
    assert!(!same(&text, reordered));
    let mut asked = question();
    assert!(!same(&text, &asked.to_string()));
    asked["command"]["operation"] = json!("propose");
    assert!(!same(&question().to_string(), &asked.to_string()));
    assert!(!same("not a request", &question().to_string()));
}
