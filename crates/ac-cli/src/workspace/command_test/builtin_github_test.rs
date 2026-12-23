// serial_queue's helpers take Overlord and pane from here.
use super::{
    Workspace,
    delivery::{Overlord, pane, until},
    import_records,
};
use serde_json::json;
use std::{path::Path, process::Command};

fn run(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().into()
}

#[path = "serial_queue.rs"]
mod serial_queue;

fn workspace() -> Workspace {
    let w = Workspace::new();
    w.open();
    let records = [
        json!({"type":"session_meta","payload":{"id":"builtin-source"}}),
        json!({"type":"response_item","timestamp":"2026-12-05T00:00:00Z","payload":{"type":"message","role":"user","id":"builtin-event","content":[{"type":"input_text","text":"Be main"}]}}),
    ];
    let snapshot = import_records(
        &w,
        &w.directory.path().join("builtin-source.jsonl"),
        &records,
    );
    let source = json!({"session":"builtin-source","event":"builtin-event","snapshot":snapshot});
    w.apply("builtin-commission","commander",json!({"operation":"commission","role":"main","sessions":["worker-b","worker-a"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Fixture"}));
    w.apply("builtin-bind","worker-b",json!({"operation":"bind","commission":"builtin-commission","generation":0,"session":"worker-b","reason":"Fixture","evidence":[{"reference":"fixture","observation":"Registered"}]}));
    w
}

#[test]
fn landing_decision_preserves_a_commander_question_until_a_real_report_reply() {
    let w = workspace();
    let task = "ws-review-task";
    w.apply("review","commander",json!({"operation":"open","title":"Review","body":"Check","requirements":"Verify","session":"worker-b","consumer":"commander"}));
    w.apply(
        "pick-review",
        "worker-b",
        json!({"operation":"take","task":task,"expected":w.basis_for(task)}),
    );
    w.apply("deliver-review","worker-b",json!({"operation":"report","task":task,"expected":w.basis_for(task),"sortie":"ws-pick-review","summary":"Checked","commit":"a".repeat(40),"evidence":[{"reference":"fixture","observation":"Checked"}]}));
    w.apply(
        "pending-question",
        "commander",
        json!({"operation":"comment","thread":task,"body":"What changed?"}),
    );
    let pending = || {
        w.show()["owed_replies"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["comment"] == "pending-question")
    };
    assert!(pending());
    let mut comment = json!({"operation":"comment","thread":task,"landing_review":true,"report":"ws-deliver-review",
        "body":json!({"verdict":"pass","review":{"reference":"fixture","observation":"Checked"}}).to_string()});
    w.apply("decision", "worker-b", comment.clone());
    assert!(pending());
    comment.as_object_mut().unwrap().remove("landing_review");
    comment["body"] = json!("The report includes the new evidence.");
    w.apply("actual-reply", "worker-b", comment);
    assert!(!pending());
}
