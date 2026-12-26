use super::*;
use serde_json::json;

#[test]
fn pi_discovery_accepts_no_sessions_and_reads_only_the_header() {
    let home = tempfile::tempdir().unwrap();
    let mut sessions = Sessions::new();
    pi(&mut sessions, home.path()).unwrap();

    let folder = home.path().join(".pi/agent/sessions/project");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("one.jsonl");
    let header = json!({"type":"session","id":"one"}).to_string();
    let mut bytes = header.into_bytes();
    bytes.push(b'\n');
    bytes.extend(std::iter::repeat_n(b'x', 2 * 1024 * 1024));
    fs::write(&path, bytes).unwrap();
    sessions.insert(("pi".into(), "one".into()), Session::default());
    pi(&mut sessions, home.path()).unwrap();
    assert_eq!(sessions[&("pi".into(), "one".into())].path, Some(path));
}

#[test]
fn pi_parent_and_child_usage_keep_distinct_identities() {
    let parent = json!({
        "id": "event-parent",
        "type": "message",
        "message": {
            "role": "assistant",
            "provider": "opengateway",
            "model": "deepseek/deepseek-v4.1-flash-eco",
            "responseId": "response-parent",
            "usage": {"input": 10, "cacheRead": 4, "cacheWrite": 2, "output": 3}
        }
    });
    match record("pi", "session", &parent).unwrap() {
        Record::Message {
            key,
            model,
            provider,
            counts,
            ..
        } => {
            assert_eq!(key, "response-parent");
            assert_eq!(provider, "opengateway");
            assert_eq!(model, "deepseek/deepseek-v4.1-flash-eco");
            assert_eq!(counts, [Some(10), Some(4), Some(2), Some(3)]);
        }
        _ => panic!("parent usage was not a message"),
    }
    let child = json!({
        "id": "event-tool",
        "type": "message",
        "message": {
            "role": "toolResult",
            "toolName": "subagent",
            "toolCallId": "call-review",
            "details": {"results": [{
                "agent": "reviewer",
                "step": 1,
                "status": "completed",
                "usageComplete": true,
                "provider": "opengateway",
                "model": "deepseek/deepseek-v4.1-flash-eco",
                "usage": {"input": 7, "cacheRead": 5, "cacheWrite": 1, "output": 6, "turns": 1},
                "usageEvents": [{"id": "response-child", "at": 123, "provider": "opengateway", "model": "deepseek/deepseek-v4.1-flash-eco", "input": 7, "cacheRead": 5, "cacheWrite": 1, "output": 6}]
            }]}
        }
    });
    match record("pi", "session", &child).unwrap() {
        Record::Messages { rows, gap, .. } => {
            assert!(!gap);
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].0, "call-review:1:0:response-child");
            assert_eq!(rows[0].1, "deepseek/deepseek-v4.1-flash-eco");
            assert_eq!(rows[0].3, [Some(7), Some(5), Some(1), Some(6)]);
            assert_eq!(rows[0].4, Some(123));
        }
        _ => panic!("child usage was not a batch"),
    }
}

#[test]
fn pi_tool_result_without_usage_is_a_gap() {
    let child = json!({"type":"message","id":"e","message":{"role":"toolResult","toolName":"subagent","details":{}}});
    assert!(matches!(
        record("pi", "session", &child).unwrap(),
        Record::Gap
    ));
}

#[test]
fn pi_interrupted_child_keeps_valid_siblings_and_marks_a_gap() {
    let child = json!({
        "type":"message",
        "id":"e",
        "message":{
            "role":"toolResult",
            "toolName":"subagent",
            "toolCallId":"call-review",
            "details":{"results":[
                {"status":"completed","provider":"opengateway","model":"deepseek/deepseek-v4.1-flash-eco","step":1,"usageComplete":true,
                 "usage":{"input":7,"cacheRead":0,"cacheWrite":0,"output":1,"turns":1},
                 "usageEvents":[{"id":"one","at":100,"provider":"opengateway","model":"deepseek/deepseek-v4.1-flash-eco","input":7,"cacheRead":0,"cacheWrite":0,"output":1}]},
                {"status":"aborted","provider":"opengateway","model":"deepseek/deepseek-v4.1-flash-eco","step":2,"usageComplete":true,
                 "usage":{"input":3,"cacheRead":0,"cacheWrite":0,"output":1,"turns":1},
                 "usageEvents":[{"id":"two","at":200,"provider":"opengateway","model":"deepseek/deepseek-v4.1-flash-eco","input":3,"cacheRead":0,"cacheWrite":0,"output":1}]}
            ]}
        }
    });
    match record("pi", "session", &child).unwrap() {
        Record::Messages { rows, gap, .. } => {
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[0].4, Some(100));
            assert_eq!(rows[1].4, Some(200));
            assert!(gap);
        }
        _ => panic!("interrupted child did not preserve its usage"),
    }
}
#[test]
fn completed_pi_child_with_a_missing_counter_is_incomplete() {
    let child = json!({
        "id": "event-tool",
        "type": "message",
        "message": {
            "role": "toolResult",
            "toolName": "subagent",
            "toolCallId": "call-partial",
            "details": {"results": [{
                "provider": "opengateway",
                "model": "deepseek/deepseek-v4.1-flash-eco",
                "status": "completed",
                "usage": {"input": 10}
            }]}
        }
    });
    assert!(matches!(
        record("pi", "session", &child).unwrap(),
        Record::Gap
    ));
}

#[test]
fn persisted_assistant_subagent_call_opens_coverage_until_its_result() {
    let parent = json!({
        "id": "event-parent",
        "type": "message",
        "message": {
            "role": "assistant",
            "provider": "opengateway",
            "model": "deepseek/deepseek-v4.1-flash-eco",
            "responseId": "response-parent",
            "usage": {"input": 10, "cacheRead": 4, "cacheWrite": 2, "output": 3},
            "content": [{"type": "toolCall", "id": "call-persisted", "name": "subagent"}]
        }
    });
    match record("pi", "session", &parent).unwrap() {
        Record::Message { opens, .. } => {
            assert_eq!(opens.len(), 1);
            assert_eq!(opens[0].0, "call-persisted");
            assert!(opens[0].1.is_none());
        }
        _ => panic!("assistant subagent call was not retained"),
    }
}

#[test]
fn pi_auxiliary_usage_is_attributed_and_unsupported_usage_is_a_gap() {
    let warm = json!({
        "id": "warm-one",
        "type": "usage",
        "kind": "cache_warm",
        "provider": "opengateway",
        "model": "deepseek/deepseek-v4.1-flash-eco",
        "usage": {"input": 12, "cacheRead": 3, "cacheWrite": 4, "output": 2}
    });
    match record("pi", "session", &warm).unwrap() {
        Record::Message {
            key,
            provider,
            counts,
            ..
        } => {
            assert_eq!(key, "auxiliary:warm-one");
            assert_eq!(provider, "opengateway");
            assert_eq!(counts, [Some(12), Some(3), Some(4), Some(2)]);
        }
        _ => panic!("persisted Pi auxiliary usage was skipped"),
    }
    let unattributed = json!({
        "id": "compact-one",
        "type": "compaction",
        "usage": {"input": 100, "cacheRead": 0, "cacheWrite": 0, "output": 20}
    });
    assert!(matches!(
        record("pi", "session", &unattributed).unwrap(),
        Record::Gap
    ));
    let future = json!({
        "id": "future-one",
        "type": "future_usage",
        "usage": {"input": 1}
    });
    assert!(matches!(
        record("pi", "session", &future).unwrap(),
        Record::Gap
    ));
}
