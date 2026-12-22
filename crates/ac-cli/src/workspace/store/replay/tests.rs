use super::{changed, same};
use crate::workspace::{generated::COMMAND_DESCRIPTIONS, types::Request};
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
        assert!(replays(&absent, &null), "null against absent {field}");
        assert!(replays(&null, &absent), "absent against null {field}");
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
fn other_requests_replay_only_the_same_fields_and_unreadable_rows_never_do() {
    let proposal = json!({"key":"k","actor":"worker-a","command":{"operation":"propose","basis":{"context_revision":1}}});
    let text = proposal.to_string();
    assert!(same(&text, &text));
    let mut moved = proposal.clone();
    moved["command"]["basis"]["context_revision"] = json!(2);
    assert!(!same(&text, &moved.to_string()));
    let reordered = r#"{"command":{"basis":{"context_revision":1},"operation":"propose"},"actor":"worker-a","key":"k"}"#;
    assert!(same(&text, reordered));
    let mut asked = question();
    assert!(!same(&text, &asked.to_string()));
    asked["command"]["operation"] = json!("propose");
    assert!(!same(&question().to_string(), &asked.to_string()));
    assert!(!same("not a request", &question().to_string()));
}

#[test]
fn an_amendment_stored_before_or_after_a_field_was_added_still_replays() {
    let amend = |digest: Option<Value>| {
        let mut request = json!({"key":"k","actor":"commander","command":{"operation":"amend","thread":"t","comment":"c","body":"Fixed"}});
        if let Some(digest) = digest {
            request["command"]["expected_digest"] = digest;
        }
        request
    };
    let typed: Request = serde_json::from_value(amend(None)).unwrap();
    let encoded = serde_json::to_value(&typed).unwrap();
    assert_eq!(
        encoded["command"].get("expected_digest"),
        Some(&Value::Null)
    );
    assert!(replays(&amend(None), &encoded), "stored before the field");
    assert!(replays(&encoded, &amend(None)), "sent by an older client");
    let named = amend(Some(json!("d")));
    assert!(!replays(&encoded, &named) && !replays(&named, &encoded));
    let mut other = encoded.clone();
    other["command"]["body"] = json!("Changed");
    assert!(!replays(&amend(None), &other));
}
