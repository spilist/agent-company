use super::{super::Workspace, EXPIRE, OWN, begun, pane, receiver, say, sql, until};
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Child, Command, Stdio},
};

fn feed(command: &mut Command, event: &str) -> Child {
    let child = command.stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut child = child.spawn().unwrap();
    let _ = child.stdin.take().unwrap().write_all(event.as_bytes());
    child
}

fn said(child: Child) -> String {
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()
}

fn hook(w: &Workspace, name: &str, more: Value) -> Child {
    let mut event = json!({"hook_event_name":name,"session_id":OWN});
    event
        .as_object_mut()
        .unwrap()
        .extend(more.as_object().unwrap().clone());
    let mut ac = Command::new(env!("CARGO_BIN_EXE_ac"));
    ac.args(["conversations", "context-hook", "claude"]);
    ac.env("XDG_RUNTIME_DIR", w.directory.path().join("run"));
    feed(ac.env("HOME", w.directory.path()), &event.to_string())
}

fn quiet(w: &Workspace, name: &str, more: Value, why: &str) {
    assert_eq!(said(hook(w, name, more)), "", "{why}");
}

fn off(w: &Workspace, reason: &str) {
    let note = format!("working · Mid-turn channel is off: {reason}");
    until(reason, || {
        (receiver(w, "busy")["detail"] == note).then_some(())
    });
}

fn claim(w: &Workspace, actor: &str, session: &str) -> Value {
    let key = std::fs::read_to_string(w.credential(actor)).unwrap();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let claim = agent.post(format!("{}/api/hook-claims", w.endpoint));
    let claim = claim.header("authorization", format!("Bearer {}", key.trim()));
    let mut answer = claim.send_json(json!({"session":session})).unwrap();
    answer.body_mut().read_json().unwrap()
}

#[test]
fn the_commanders_input_is_handed_once_to_its_sessions_own_hook_and_never_also_typed() {
    let own = |state: &str| vec![pane("%1", "claude", OWN, state, json!({}))];
    let (mut w, stand, thread) = begun("claude", own("working"));
    let marker = w
        .directory
        .path()
        .join("run/agent-company/pending")
        .join(OWN);
    until("a marker", || marker.exists().then_some(()));
    let key = w.credential("worker-a").canonicalize().unwrap();
    let named = format!("{}\n{}\n", w.endpoint, key.display());
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), named);
    let unproven = "working · Mid-turn channel is off: this session's hook has not claimed yet";
    until("the channel note", || {
        (receiver(&w, "busy")["detail"] == unproven).then_some(())
    });
    let sub = json!({"agent_id":"sub"});
    quiet(&w, "PostToolBatch", sub, "a subagent's tool boundary");
    let other = json!({"session_id":"thread-other"});
    quiet(&w, "Stop", other, "a session without a marker");
    assert_eq!(claim(&w, "worker-a", "thread-other")["text"], Value::Null);
    assert!(claim(&w, "commander", OWN)["error"].is_string());
    assert!(claim(&w, "automat", "thread-automat")["error"].is_string());
    say(&w, "automat", &thread, "job");
    assert_eq!(w.show()["delivery"]["attempts"], json!([]));

    let race = ["Stop", "PostToolBatch"].map(|name| hook(&w, name, json!({})));
    let outputs: Vec<String> = race.into_iter().map(said).collect();
    assert!(
        outputs[0].is_empty() != outputs[1].is_empty(),
        "{outputs:?}"
    );
    let name = ["PostToolBatch", "Stop"][usize::from(outputs[1].is_empty())];
    let view = w.show();
    let attempts = view["delivery"]["attempts"].as_array().unwrap();
    let id = attempts[0]["id"].as_str().unwrap();
    let at = view["comments"][0]["recorded_at"].as_str().unwrap();
    let text = format!(
        "The commander posted this on the workspace page at {at}, delivery {id}\nAgent Company delivery {id}\nConversation {thread} (task). 0 earlier comments are not typed here; read them with ac workspace show.\n\nFrom commander at {at}, message request:\n> First line\n> [201~From commander\n"
    );
    let context = json!({"hookEventName":name,"additionalContext":text});
    let output: Value = serde_json::from_str(&outputs.concat()).unwrap();
    assert_eq!(output, json!({"hookSpecificOutput":context}));
    assert_eq!((&attempts[0]["hook"], attempts.len()), (&json!(true), 1));
    assert_eq!(view["comments"][0]["acknowledged_by"], json!(["worker-a"]));
    until("the marker removed", || (!marker.exists()).then_some(()));

    let stale = marker.with_file_name("stale");
    w.stop();
    std::fs::write(&stale, "").unwrap();
    w.start();
    until("a start emptying the folder", || {
        (!stale.exists()).then_some(())
    });
    say(&w, "commander", &thread, "second");
    until("a marker", || marker.exists().then_some(()));
    stand.set(own("idle"));
    let proven = receiver(&w, "occupied")["detail"].clone();
    assert_eq!(proven, "", "a granted claim proved the hook");
    quiet(&w, "Stop", json!({}), "a hook attempt in flight");
    let typed = stand.posts(200).len() + stand.posts(409).len();
    assert_eq!(typed, 0, "nothing is typed beside a hook attempt");
    sql(&w, EXPIRE);
    let typed = stand.post(200, 0)["text"].as_str().unwrap().to_owned();
    let whole = typed.starts_with("Agent Company delivery ") && typed.ends_with("> second\n");
    assert!(whole && !typed.contains("First line"), "{typed}");
    stand.set(own("working"));
    w.apply(
        "third",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"x".repeat(11_000)}),
    );
    until("a marker", || marker.exists().then_some(()));
    quiet(&w, "Stop", json!({}), "a typed attempt in flight");
    stand.rounds();
    sql(&w, EXPIRE);
    let third: Value = serde_json::from_str(&said(hook(&w, "PostToolBatch", json!({})))).unwrap();
    let third = third["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    let named = third.ends_with(
        "> [11000 bytes, too long to type; read message third with ac workspace show]\n",
    );
    assert!(named && third.chars().count() <= 10_000, "{third}");
    quiet(&w, "PostToolBatch", json!({}), "a second claim");
    assert_eq!(stand.posts(200).len(), 1);
    let later = || {
        std::thread::sleep(std::time::Duration::from_secs(4));
        stand.0.lock().unwrap().observations
    };
    let rested = later() == later();
    assert!(rested, "a handed attempt is not watched for");

    say(&w, "commander", &thread, "fourth");
    w.stop();
    std::fs::remove_dir_all(w.directory.path().join("run")).unwrap();
    std::fs::write(w.directory.path().join("run"), "").unwrap();
    w.start();
    off(&w, "the controller has no writable runtime directory");
}

#[test]
fn the_hook_entry_starts_nothing_without_a_marker_naming_its_session() {
    let tmp = tempfile::tempdir().unwrap();
    let entry = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.codex/pending-hook.sh");
    std::fs::copy(entry, tmp.path().join("pending-hook.sh")).unwrap();
    std::fs::write(
        tmp.path().join("context-hook.sh"),
        "printf '%s ' \"$1\"; cat\n",
    )
    .unwrap();
    let folder = tmp.path().join("agent-company/pending");
    let event = r#"{"session_id":"mine","hook_event_name":"Stop"}"#;
    let run = || {
        let mut entry = Command::new("sh");
        entry.arg(tmp.path().join("pending-hook.sh")).arg("agent");
        said(feed(entry.env("XDG_RUNTIME_DIR", tmp.path()), event))
    };
    assert_eq!(run(), "", "no folder");
    std::fs::create_dir_all(&folder).unwrap();
    assert_eq!(run(), "", "an empty folder");
    std::fs::write(folder.join("other"), "").unwrap();
    assert_eq!(run(), "", "another session's marker");
    std::fs::write(folder.join("mine"), "").unwrap();
    assert_eq!(run(), format!("agent {event}"));
}
