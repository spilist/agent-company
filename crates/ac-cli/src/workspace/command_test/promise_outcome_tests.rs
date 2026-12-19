use super::super::import_records;
use super::*;
use rusqlite::Connection;

fn bound_promise<'a>(view: &'a Value, id: &str) -> &'a Value {
    view["promises"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == id)
        .unwrap()
}

#[test]
fn a_preserved_conversation_source_can_ground_a_promise_without_a_comment_source() {
    let w = Workspace::new();
    let main = start(&w);
    let original = w.show()["comments"][0]["source"].clone();
    w.apply(
        "cli-source-promise",
        "worker-a",
        json!({
            "operation":"promise",
            "thread":main,
            "source":null,
            "source_observation":original,
            "body":"I will keep the terminal commitment.",
            "deadline":"2099-12-20T00:00:00Z"
        }),
    );
    let view = w.show();
    let promise = bound_promise(&view, "cli-source-promise");
    assert_eq!(promise["source_kind"], "conversation");
    assert_eq!(promise["source_session"], original["session"]);
    assert_eq!(promise["source_event"], original["event"]);
    assert_eq!(promise["source_snapshot"], original["snapshot"]);
    assert_eq!(promise["source_digest"], original["snapshot"]);
    assert_eq!(
        promise["source"],
        format!(
            "{}:{}",
            original["session"].as_str().unwrap(),
            original["event"].as_str().unwrap()
        )
    );
    assert!(view["message_outcomes"].as_array().unwrap().is_empty());
    w.reject(
        "both-sources",
        "worker-a",
        json!({"operation":"promise","thread":main,"source":"intent","source_observation":original,"body":"Ambiguous source.","deadline":"2099-12-20T00:00:00Z"}),
    );
    w.reject(
        "no-source",
        "worker-a",
        json!({"operation":"promise","thread":main,"source":null,"body":"No source.","deadline":"2099-12-20T00:00:00Z"}),
    );
}

#[test]
fn observation_utterance_must_name_an_assistant_event_in_the_preserved_snapshot() {
    let w = Workspace::new();
    let main = start(&w);
    let log = w.directory.path().join("utterance-source.jsonl");
    let records = [
        json!({"type":"session_meta","payload":{"id":"utterance-session"}}),
        json!({"type":"response_item","timestamp":"2026-12-05T00:00:00Z","payload":{"type":"message","role":"user","id":"utterance-request","content":[{"type":"input_text","text":"Please keep the flow."}]}}),
        json!({"type":"response_item","timestamp":"2026-12-05T00:00:01Z","payload":{"type":"message","role":"assistant","id":"utterance-reply","content":[{"type":"output_text","text":"I will keep the flow."}]}}),
    ];
    let snapshot = import_records(&w, &log, &records);
    let observed =
        json!({"session":"utterance-session","event":"utterance-request","snapshot":snapshot});
    w.apply(
        "observation-utterance",
        "worker-a",
        json!({"operation":"promise","thread":main,"source":null,"source_observation":observed,"utterance":"utterance-reply","body":"I will keep the flow.","deadline":"2099-12-20T00:00:00Z"}),
    );
    for (key, utterance) in [
        ("observation-user-utterance", "utterance-request"),
        ("observation-missing-utterance", "missing-reply"),
    ] {
        w.reject(
            key,
            "worker-a",
            json!({"operation":"promise","thread":main,"source":null,"source_observation":observed,"utterance":utterance,"body":"I will not keep it.","deadline":"2099-12-20T00:00:00Z"}),
        );
    }
}

#[test]
fn work_outcome_may_link_a_commander_message_to_a_task_from_another_conversation() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let side = w.apply(
        "side",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Please connect this request to the recorded work.","session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    w.reject(
        "missing-work",
        "worker-a",
        json!({"operation":"message_outcome","thread":side,"source":"side","kind":"work","reference":"missing-task"}),
    );
    assert!(w.show()["message_outcomes"].as_array().unwrap().is_empty());
    w.apply(
        "linked-work",
        "worker-a",
        json!({"operation":"message_outcome","thread":side,"source":"side","kind":"work","reference":task}),
    );
    let view = w.show();
    let outcome = view["message_outcomes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["thread"] == side)
        .unwrap();
    assert_eq!(outcome["source"], "side");
    assert_eq!(outcome["kind"], "work");
    assert_eq!(outcome["reference"], task);
}

#[test]
fn a_board_finding_is_dismissed_through_the_workspace_operation_without_a_promise() {
    let w = Workspace::new();
    let main = start(&w);
    w.apply(
        "finding-utterance",
        "worker-a",
        json!({"operation":"comment","thread":main,"body":"I will repair the board."}),
    );
    let view = w.show();
    let source = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "intent")
        .unwrap()["source"]
        .clone();
    let utterance = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "finding-utterance")
        .unwrap()["source"]
        .clone();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "INSERT INTO workspace_promise_screenings(id,candidate,source_session,source_event,source_snapshot,source_text,utterance_kind,utterance_ref,utterance_digest,utterance_text,thread,evaluator,status,classification,probability,recorded_at,single_utterance) VALUES (?1,'candidate-proc-1',?2,?3,?4,?5,'comment',?6,?7,?8,?9,'eval-proc','done','promise',0.92,?10,1)",
        rusqlite::params![
            "finding-proc-1",
            source["session"].as_str().unwrap(),
            source["event"].as_str().unwrap(),
            source["snapshot"].as_str().unwrap(),
            "Please repair the board.",
            utterance["event"].as_str().unwrap(),
            utterance["snapshot"].as_str().unwrap(),
            "I will repair the board.",
            main,
            "2026-12-19T00:00:00.000Z"
        ],
    )
    .unwrap();
    drop(db);
    let shown = w.show();
    let finding = shown["promise_findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == "finding-proc-1")
        .unwrap()
        .clone();
    assert_eq!(finding["status"], "open");
    assert!(
        finding["command"]
            .as_str()
            .unwrap()
            .contains("ac workspace promise")
    );
    w.reject(
        "dismiss-wrong-thread",
        "worker-b",
        json!({"operation":"dismiss_promise_finding","thread":"other-thread","finding":"finding-proc-1","reason":"Not a commitment."}),
    );
    let dismissed = std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
        .args([
            "workspace",
            "dismiss-finding",
            &main,
            "finding-proc-1",
            "This was status.",
        ])
        .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
        .env("AC_SESSION_CREDENTIAL", w.credential("commander"))
        .env("AC_REPLY_KEY", "dismiss-proc")
        .output()
        .unwrap();
    assert!(
        dismissed.status.success(),
        "{}",
        String::from_utf8_lossy(&dismissed.stderr)
    );
    let shown = w.show();
    assert_eq!(shown["promise_findings"][0]["status"], "dismissed");
    assert!(shown["promises"].as_array().unwrap().is_empty());
}
