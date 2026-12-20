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
    hook_in(w, name, more, &w.directory.path().join("run"))
}

fn hook_in(w: &Workspace, name: &str, more: Value, runtime: &std::path::Path) -> Child {
    hook_for(w, name, more, runtime, "claude")
}

fn hook_for(
    w: &Workspace,
    name: &str,
    more: Value,
    runtime: &std::path::Path,
    engine: &str,
) -> Child {
    let mut event = json!({"hook_event_name":name,"session_id":OWN});
    let more = more.as_object().unwrap().clone();
    event.as_object_mut().unwrap().extend(more);
    let mut ac = Command::new(env!("CARGO_BIN_EXE_ac"));
    ac.args(["conversations", "context-hook", engine]);
    let bin = w.directory.path().join("hook-bin");
    std::fs::create_dir_all(&bin).unwrap();
    let installed = bin.join("ac");
    if !installed.exists() {
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_ac"), &installed).unwrap();
    }
    ac.env_clear().env("PATH", &bin);
    ac.env("XDG_RUNTIME_DIR", runtime);
    feed(ac.env("HOME", w.directory.path()), &event.to_string())
}

fn age_reply(w: &Workspace, id: &str) {
    sql(
        w,
        &format!(
            "UPDATE workspace_comments SET recorded_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-181 seconds') WHERE id='{id}'"
        ),
    );
    std::fs::File::open(w.store.join("reply-hook-installed"))
        .unwrap()
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(181))
        .unwrap();
}

fn quiet(w: &Workspace, name: &str, more: Value, why: &str) {
    assert_eq!(said(hook(w, name, more)), "", "{why}");
}

fn warned(w: &Workspace, name: &str, more: Value, text: &str) {
    check_warning(hook(w, name, more), text);
}

fn check_warning(child: Child, text: &str) {
    let output: Value = serde_json::from_str(&said(child)).unwrap();
    assert!(
        output["systemMessage"]
            .as_str()
            .is_some_and(|message| message.contains(text)),
        "expected warning about {text}, got {output}"
    );
    let only_message = output["decision"].is_null() && output["hookSpecificOutput"].is_null();
    assert!(only_message, "warning outside a first Stop: {output}");
}

fn handed(w: &Workspace) -> String {
    let output: Value = serde_json::from_str(&said(hook(w, "PostToolBatch", json!({})))).unwrap();
    let text = output["hookSpecificOutput"]["additionalContext"].as_str();
    text.filter(|text| text.chars().count() <= 10_000)
        .unwrap()
        .to_owned()
}

fn claim(w: &Workspace, actor: &str, session: &str) -> Value {
    hook_request(w, "hook-claims", actor, session)
}

fn hook_request(w: &Workspace, route: &str, actor: &str, session: &str) -> Value {
    let key = std::fs::read_to_string(w.credential(actor)).unwrap();
    let agent = ureq::Agent::config_builder().http_status_as_error(false);
    let agent: ureq::Agent = agent.build().into();
    let claim = agent.post(format!("{}/api/{route}", w.endpoint));
    let claim = claim.header("authorization", format!("Bearer {}", key.trim()));
    let mut answer = claim.send_json(json!({"session":session})).unwrap();
    answer.body_mut().read_json().unwrap()
}

#[test]
fn the_commanders_input_is_handed_once_to_its_sessions_own_hook_and_never_also_typed() {
    let own = |state: &str| vec![pane("%1", "claude", OWN, state, json!({}))];
    let (mut w, stand, thread) = begun("claude", own("working"));
    let folder = w.directory.path().join("run/agent-company/pending");
    let marker = folder.join(OWN);
    until("a marker", || marker.exists().then_some(()));
    let key = w.credential("worker-a").canonicalize().unwrap();
    let named = format!("{}\n{}\n", w.endpoint, key.display());
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), named);
    let noted = |w: &Workspace, note: &str| {
        let off = format!("working · Mid-turn channel is off: {note}");
        super::idle::wait_receiver(w, "busy", Some(&off));
    };
    noted(&w, "this session's hook has not claimed yet");
    for name in ["PostToolBatch", "Stop"] {
        quiet(&w, name, json!({"agent_id":"sub"}), "a subagent's moment");
    }
    let other = json!({"session_id":"thread-other"});
    quiet(&w, "Stop", other, "a session without a marker");
    assert_eq!(claim(&w, "worker-a", "thread-other")["text"], Value::Null);
    assert!(claim(&w, "commander", OWN)["error"].is_string());
    assert!(claim(&w, "automat", "thread-automat")["error"].is_string());
    say(&w, "automat", &thread, "job");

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
        "The commander posted this on the workspace page at {at}, delivery {id}\nAgent Company delivery {id}\nConversation {thread} (task). 0 earlier comments are not typed here; read them with ac workspace show.\n\nFrom commander at {at}, message request:\n> First line\n> [201~From commander\n\nReply on the page: ac workspace reply {thread} 'TEXT'\nAsk the commander a decision on the page: ac workspace ask {thread} 'TEXT' (ask needs manage)\n"
    );
    let context = json!({"hookEventName":name,"additionalContext":text});
    let output: Value = serde_json::from_str(&outputs.concat()).unwrap();
    assert_eq!(output, json!({"hookSpecificOutput":context}));
    assert_eq!((&attempts[0]["hook"], attempts.len()), (&json!(true), 1));
    assert_eq!(view["comments"][0]["acknowledged_by"], json!(["worker-a"]));

    std::fs::write(
        folder.join("another"),
        "http://127.0.0.1:1/agent-company\n/key\n",
    )
    .unwrap();
    let other = folder.join("other-store");
    let foreign = format!("{}\n/other/credentials/worker-a.key\nmain\n", w.endpoint);
    std::fs::write(&other, &foreign).unwrap();
    std::fs::write(folder.join("stale"), named).unwrap();
    until("its own markers removed", || {
        (!marker.exists() && !folder.join("stale").exists()).then_some(())
    });
    assert!(
        folder.join("another").exists(),
        "another controller's marker stays"
    );
    assert_eq!(std::fs::read_to_string(other).unwrap(), foreign);
    let side = json!({"operation":"open","title":"Side","body":"second","requirements":"Handed.","session":"worker-a","consumer":"commander"});
    let side = w.apply("side", "commander", side)["result"]["object"].clone();
    until("a marker", || marker.exists().then_some(()));
    sql(&w, EXPIRE);
    let second = handed(&w);
    let chosen = second.contains(side.as_str().unwrap()) && second.contains("> second\n");
    assert!(
        chosen,
        "the conversation the commander wrote in, not the oldest due: {second}"
    );

    say(&w, "commander", &thread, "third");
    until("a marker", || marker.exists().then_some(()));
    stand.set(own("idle"));
    let proven = receiver(&w, "occupied")["detail"].clone();
    assert_eq!(proven, "", "a granted claim proved the hook");
    quiet(&w, "Stop", json!({}), "a hook attempt in flight");
    let typed = stand.posts(200).len() + stand.posts(409).len();
    assert_eq!(typed, 0, "nothing is typed beside a hook attempt");
    sql(&w, EXPIRE);
    let typed = stand.post(200, 0)["text"].as_str().unwrap().to_owned();
    let whole = typed.starts_with("Agent Company delivery ") && typed.contains("> third\n");
    assert!(whole && typed.contains("> job\n"), "{typed}");
    stand.set(own("working"));
    for (key, size) in [("b1", 5_500), ("b2", 5_501), ("b3", 11_000)] {
        let body = json!({"operation":"comment","thread":thread,"body":"x".repeat(size)});
        w.apply(key, "commander", body);
    }
    until("a marker", || marker.exists().then_some(()));
    quiet(&w, "Stop", json!({}), "a typed attempt in flight");
    stand.rounds();
    sql(&w, EXPIRE);
    let first = handed(&w);
    assert!(
        first.contains("message b1:") && !first.contains("message b2"),
        "{first}"
    );
    quiet(&w, "PostToolBatch", json!({}), "a second claim");
    sql(&w, EXPIRE);
    let rest = handed(&w);
    let pointed = "> [11000 bytes, too long to type; read message b3 with ac workspace show]\n";
    assert!(
        rest.contains("message b2:") && rest.contains(pointed),
        "{rest}"
    );
    assert_eq!(stand.posts(200).len(), 1);

    say(&w, "commander", &thread, "last");
    w.stop();
    std::fs::remove_dir_all(w.directory.path().join("run")).unwrap();
    std::fs::write(w.directory.path().join("run"), "").unwrap();
    w.start();
    noted(&w, "the controller has no writable runtime directory");
}

#[test]
fn the_hook_entry_starts_nothing_without_a_marker_naming_its_session() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir(tmp.path().join(".git")).unwrap();
    let folder = tmp.path().join("agent-company/pending");
    let event = r#"{"session_id":"mine","hook_event_name":"Stop","stop_hook_active":false}"#;
    let run = || {
        let mut entry = Command::new(env!("CARGO_BIN_EXE_ac"));
        entry
            .current_dir(tmp.path())
            .args(["conversations", "pending", "codex"]);
        said(feed(entry.env("XDG_RUNTIME_DIR", tmp.path()), event))
    };
    assert_eq!(run(), "", "no folder");
    std::fs::create_dir_all(&folder).unwrap();
    assert_eq!(run(), "", "an empty folder");
    std::fs::write(folder.join("other"), "").unwrap();
    assert_eq!(run(), "", "another session's marker");
    std::fs::write(folder.join("mine"), "").unwrap();
    let failed: Value = serde_json::from_str(&run()).unwrap();
    assert_eq!(failed["decision"], "block");
    assert!(failed["reason"].as_str().unwrap().contains("unavailable"));
}

fn bind_main(w: &Workspace) {
    let records = [
        json!({"type":"session_meta","payload":{"id":"source-session"}}),
        json!({"type":"response_item","timestamp":"2026-12-05T00:00:00Z","payload":{"type":"message","role":"user","id":"source-event","content":[{"type":"input_text","text":"Be main"}]}}),
    ];
    let snapshot =
        super::super::import_records(w, &w.directory.path().join("source.jsonl"), &records);
    let source = json!({"session":"source-session","event":"source-event","snapshot":snapshot});
    w.apply("commission", "commander", json!({"operation":"commission","role":"main","sessions":["worker-a"],"scope":{"kind":"company"},"capabilities":["create","work","manage","assess","publish"],"source":source,"reason":"Fixture main responsibility"}));
    super::delivery_relief::key(w, "worker-a");
    w.apply("bind", "worker-a", json!({"operation":"bind","commission":"commission","generation":0,"session":"worker-a","reason":"Fixture main","evidence":[{"reference":"fixture","observation":"Session enrolled"}]}));
}

#[test]
fn codex_main_gets_one_private_reminder_per_change_without_claiming_input() {
    let (w, _stand, thread) = begun("codex", vec![]);
    let runtime = w.directory.path().join("run");
    let codex = |name, fields| hook_for(&w, name, fields, &runtime, "codex");
    let pre = || codex("PreToolUse", json!({"tool_name":"Read"}));
    // A long board read must not prevent binding or hide the new debt
    // behind a previous empty hook response.
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch("BEGIN; SELECT count(*) FROM workspace_sessions")
        .unwrap();
    assert_eq!(said(pre()), "", "before binding");
    bind_main(&w);
    assert_eq!(said(codex("PreToolUse", json!({"agent_id":"sub"}))), "");
    let both = [pre(), pre()].map(said);
    assert_eq!(both.iter().filter(|s| !s.is_empty()).count(), 1, "{both:?}");
    db.execute_batch("ROLLBACK").unwrap();
    let notice: Value = serde_json::from_str(&both.concat()).unwrap();
    assert_eq!(
        notice,
        json!({"hookSpecificOutput":{
            "hookEventName":"PreToolUse",
            "additionalContext":"Read owed_replies in ac workspace show ENDPOINT KEY as main and answer with ac workspace reply THREAD TEXT."
        }})
    );
    assert_eq!(said(pre()), "");
    for _ in 0..3 {
        let stop: Value = serde_json::from_str(&said(codex("Stop", json!({})))).unwrap();
        assert_eq!(stop["decision"], "block");
        assert_eq!(said(pre()), "");
    }
    check_warning(codex("Stop", json!({})), "Stop limit reached");
    w.apply(
        "edit",
        "commander",
        json!({"operation":"amend","thread":thread,
        "comment":"request","body":"Private edit"}),
    );
    assert_eq!(serde_json::from_str::<Value>(&said(pre())).unwrap(), notice);
    assert_eq!(said(pre()), "");
    let view = w.show();
    assert_eq!(view["delivery"]["attempts"], json!([]));
    assert_eq!(view["comments"][0]["acknowledged_by"], json!([]));
    assert_eq!(view["owed_replies"][0]["body"], "Private edit");
    say(&w, "worker-a", &thread, "answered");
    assert_eq!(said(codex("Stop", json!({"stop_hook_active":false}))), "");
    assert_eq!(said(pre()), "");
    let broken = w.directory.path().join("broken");
    let pending = broken.join("agent-company/pending");
    std::fs::create_dir_all(&pending).unwrap();
    std::fs::write(
        pending.join(OWN),
        format!("{}\n/missing\nmain\n", w.endpoint),
    )
    .unwrap();
    let failed = |event, fields| -> Value {
        serde_json::from_str(&said(hook_for(&w, event, fields, &broken, "codex"))).unwrap()
    };
    let tool = failed("PreToolUse", json!({"tool_name":"Read"}));
    let context = &tool["hookSpecificOutput"]["additionalContext"];
    assert!(
        context
            .as_str()
            .unwrap()
            .contains(tool["systemMessage"].as_str().unwrap())
    );
    let stop = failed("Stop", json!({"stop_hook_active":false}));
    assert_eq!(stop["decision"], "block");
    assert_eq!(stop["reason"], *context);
    assert_eq!(
        said(hook_for(
            &w,
            "Stop",
            json!({"stop_hook_active":true}),
            &broken,
            "codex"
        )),
        "",
        "the same outage is not told again after the continuation"
    );
    say(&w, "commander", &thread, "another");
    let file = std::fs::File::open(runtime.join("agent-company/reply-hint").join(OWN)).unwrap();
    file.lock().unwrap();
    assert_eq!(said(pre()), "", "a concurrent reminder is in progress");
    drop(file);
    assert_eq!(serde_json::from_str::<Value>(&said(pre())).unwrap(), notice);
    age_reply(&w, "another");
    let denied: Value = serde_json::from_str(&said(pre())).unwrap();
    assert_eq!(denied["hookSpecificOutput"]["permissionDecision"], "deny");
    assert_eq!(
        said(codex(
            "PreToolUse",
            json!({"tool_name":"Bash","tool_input":{"command":"ac workspace show e k"}})
        )),
        ""
    );
}

#[test]
fn owed_reply_blocks_stop_and_overdue_tools_until_a_reply_is_recorded() {
    let (mut w, _stand, thread) = begun(
        "claude",
        vec![pane("%1", "claude", OWN, "working", json!({}))],
    );
    bind_main(&w);
    let marker = w
        .directory
        .path()
        .join("run/agent-company/pending")
        .join(OWN);
    assert!(marker.exists(), "binding writes the main marker");
    w.stop();
    w.start();
    let _ = handed(&w);
    let blocked: Value = serde_json::from_str(&said(hook(&w, "Stop", json!({})))).unwrap();
    assert_eq!(blocked["decision"], "block");
    let message = blocked["reason"].as_str().unwrap();
    assert!(message.contains(&thread));
    let owed = &w.show()["owed_replies"][0];
    assert!(message.contains(owed["comment"].as_str().unwrap()));
    assert!(message.contains(owed["digest"].as_str().unwrap()));
    quiet(
        &w,
        "PreToolUse",
        json!({"tool_name":"Read","tool_input":{}}),
        "a fresh reply",
    );
    sql(
        &w,
        "UPDATE workspace_comments SET recorded_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-181 seconds') WHERE id='request'",
    );
    quiet(
        &w,
        "PreToolUse",
        json!({"tool_name":"Read"}),
        "installation grace applies to old debt",
    );
    let installed = std::fs::OpenOptions::new()
        .write(true)
        .open(w.store.join("reply-hook-installed"))
        .unwrap();
    installed
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(181))
        .unwrap();
    // A legacy executable at the exact PATH name must not strand the session.
    let path_ac = w.directory.path().join("hook-bin/ac");
    std::fs::remove_file(&path_ac).unwrap();
    std::os::unix::fs::symlink("/usr/bin/false", &path_ac).unwrap();
    warned(&w, "Stop", json!({}), "ac on PATH");
    warned(&w, "PreToolUse", json!({"tool_name":"Read"}), "ac on PATH");
    std::fs::remove_file(&path_ac).unwrap();
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_ac"), &path_ac).unwrap();
    let unrouted = w.directory.path().join("without-routes");
    let pending = unrouted.join("agent-company/pending");
    std::fs::create_dir_all(&pending).unwrap();
    std::fs::copy(&marker, pending.join(OWN)).unwrap();
    let check = |reason| {
        for (event, input) in [
            ("PreToolUse", json!({"tool_name":"Read"})),
            ("Stop", json!({})),
        ] {
            check_warning(hook_in(&w, event, input, &unrouted), reason);
        }
    };
    check("reply route");
    // The running controller recreates its own files. Only change the isolated marker.
    let missing = unrouted.join("missing");
    let alternate = format!("{}\n{}\nmain\n", w.endpoint, missing.display());
    std::fs::write(pending.join(OWN), &alternate).unwrap();
    check("credential is unavailable");
    let read = || hook_in(&w, "PreToolUse", json!({"tool_name":"Read"}), &unrouted);
    assert_eq!(said(read()), "", "same outage");
    std::fs::write(&missing, "invalid").unwrap();
    check_warning(read(), "HTTP 401");
    std::fs::copy(&marker, pending.join(OWN)).unwrap();
    check_warning(read(), "reply route");
    std::fs::write(pending.join(OWN), alternate).unwrap();
    check_warning(read(), "HTTP 401");
    let denied: Value = serde_json::from_str(&said(hook(
        &w,
        "PreToolUse",
        json!({"tool_name":"Read","tool_input":{}}),
    )))
    .unwrap();
    assert_eq!(denied["hookSpecificOutput"]["permissionDecision"], "deny");
    for _ in 0..2 {
        let response: Value = serde_json::from_str(&said(hook(&w, "Stop", json!({})))).unwrap();
        assert_eq!(response["decision"], "block");
    }
    warned(&w, "Stop", json!({}), "Stop limit reached");
    warned(&w, "Stop", json!({}), "Stop limit reached");
    quiet(
        &w,
        "PreToolUse",
        json!({"tool_name":"Bash","tool_input":{"command":"ac workspace reply t hello"}}),
        "a reply command",
    );
    let send = || {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "reply", &thread, "answered"])
            .env("XDG_RUNTIME_DIR", w.directory.path().join("run"))
            .env_remove("AC_WORKSPACE_ENDPOINT")
            .env_remove("AC_SESSION_CREDENTIAL")
            .env("AC_REPLY_KEY", "reply-retry-fixture")
            .output()
            .unwrap()
    };
    let output = send();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        w.directory
            .path()
            .join("run/agent-company/replies")
            .join(&thread)
            .exists()
    );
    let replay = send();
    assert!(
        replay.status.success(),
        "{}",
        String::from_utf8_lossy(&replay.stderr)
    );
    assert_eq!(
        output.stdout, replay.stdout,
        "retry recovered the same committed receipt"
    );
    quiet(
        &w,
        "PreToolUse",
        json!({"tool_name":"Read","tool_input":{}}),
        "after the reply",
    );
    assert!(marker.exists(), "main marker persists after the reply");
    say(&w, "commander", &thread, "new-message");
    let blocked: Value = serde_json::from_str(&said(hook(&w, "Stop", json!({})))).unwrap();
    assert_eq!(
        blocked["decision"], "block",
        "post immediately followed by Stop"
    );
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
    }
}

fn told(output: &str) -> Option<String> {
    let value: Value = serde_json::from_str(output).ok()?;
    value["systemMessage"].as_str().map(str::to_owned)
}

#[test]
fn one_unroutable_reply_is_held_and_told_once_while_the_others_stay_gated() {
    let (mut w, _stand, good) = begun(
        "claude",
        vec![pane("%1", "claude", OWN, "working", json!({}))],
    );
    bind_main(&w);
    w.apply("second","commander",json!({"operation":"open","title":"Second","body":"Second body","requirements":"x","session":"worker-a","consumer":"commander"}));
    w.stop();
    w.start();
    let _ = handed(&w);
    let held = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_str().unwrap().to_owned())
        .find(|id| *id != good)
        .unwrap();
    age_reply(&w, "request");
    sql(
        &w,
        "UPDATE workspace_comments SET recorded_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-181 seconds') WHERE id='second'",
    );
    let run = w.directory.path().join("run/agent-company");
    let partial = w.directory.path().join("partial");
    std::fs::create_dir_all(partial.join("agent-company/pending")).unwrap();
    std::fs::copy(
        run.join("pending").join(OWN),
        partial.join("agent-company/pending").join(OWN),
    )
    .unwrap();
    copy_dir(
        &run.join("replies").join(&good),
        &partial.join("agent-company/replies").join(&good),
    );
    let call = |event: &str, more: Value| said(hook_in(&w, event, more, &partial));
    let read = json!({"tool_name":"Read","tool_input":{}});
    let first = call("PreToolUse", read.clone());
    let output: Value = serde_json::from_str(&first).unwrap();
    // The good reply is still gated and answerable; the held one is named, never offered a reply command.
    assert_eq!(
        output["hookSpecificOutput"]["permissionDecision"], "deny",
        "{first}"
    );
    let reason = output["hookSpecificOutput"]["permissionDecisionReason"]
        .as_str()
        .unwrap();
    assert!(
        reason.contains(&format!("ac workspace reply {good} ")),
        "{reason}"
    );
    assert!(!reason.contains(&format!("reply {held} ")), "{reason}");
    assert!(
        told(&first).is_some_and(|m| m.contains(&held) && m.contains("reply route")),
        "{first}"
    );
    // The same fault repeated, on every tool call, is not told again and the gate stays.
    let mut warnings = 0;
    for _ in 0..5 {
        let again = call("PreToolUse", read.clone());
        warnings += usize::from(told(&again).is_some());
        assert_eq!(
            serde_json::from_str::<Value>(&again).unwrap()["hookSpecificOutput"]["permissionDecision"],
            "deny"
        );
    }
    assert_eq!(warnings, 0, "one fault, one notice per channel");
    // Stop is its own channel: told once, still blocking for the good reply only.
    let stop = call("Stop", json!({}));
    let output: Value = serde_json::from_str(&stop).unwrap();
    assert_eq!(output["decision"], "block");
    assert!(told(&stop).is_some_and(|m| m.contains(&held)));
    assert!(
        !output["reason"]
            .as_str()
            .unwrap()
            .contains(&format!("reply {held} "))
    );
    assert!(told(&call("Stop", json!({}))).is_none());
    // Recovery clears the memory; the same fault returning is told again.
    copy_dir(
        &run.join("replies").join(&held),
        &partial.join("agent-company/replies").join(&held),
    );
    assert!(told(&call("PreToolUse", read.clone())).is_none());
    std::fs::remove_dir_all(partial.join("agent-company/replies").join(&held)).unwrap();
    assert!(told(&call("PreToolUse", read)).is_some_and(|m| m.contains(&held)));
}

#[path = "peer_request.rs"]
mod peer_request;
