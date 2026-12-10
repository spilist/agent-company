use super::*;

#[test]
fn delegated_open_without_capture_exposes_unknown_and_replays_original_receipt() {
    let w = Workspace::new();
    let command = json!({"operation":"open","title":"Original request","body":"Work","requirements":"One condition","session":"worker-a","consumer":"commander"});
    let first = w.apply("source-unknown", "commander", command.clone());
    assert_eq!(first["work_source"]["state"], "unknown");
    assert_eq!(w.apply("source-unknown", "commander", command), first);
    let source = w.show()["work_sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["task"] == "ws-source-unknown-task")
        .unwrap()
        .clone();
    assert_eq!(source["state"], "unknown");
    assert!(source.get("messages").is_none());
}
