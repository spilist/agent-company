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
    let more = more.as_object().unwrap().clone();
    event.as_object_mut().unwrap().extend(more);
    let mut ac = Command::new(env!("CARGO_BIN_EXE_ac"));
    ac.args(["conversations", "context-hook", "claude"]);
    let bin = w.directory.path().join("hook-bin");
    std::fs::create_dir_all(&bin).unwrap();
    let installed = bin.join("ac");
    if !installed.exists() {
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_ac"), &installed).unwrap();
    }
    ac.env("PATH", &bin);
    ac.env("XDG_RUNTIME_DIR", w.directory.path().join("run"));
    feed(ac.env("HOME", w.directory.path()), &event.to_string())
}

fn quiet(w: &Workspace, name: &str, more: Value, why: &str) {
    assert_eq!(said(hook(w, name, more)), "", "{why}");
}

fn warned(w: &Workspace, name: &str, more: Value, text: &str) {
    let output: Value = serde_json::from_str(&said(hook(w, name, more))).unwrap();
    assert!(output["systemMessage"].as_str().unwrap().contains(text));
}

fn handed(w: &Workspace) -> String {
    let output: Value = serde_json::from_str(&said(hook(w, "PostToolBatch", json!({})))).unwrap();
    let text = output["hookSpecificOutput"]["additionalContext"].as_str();
    text.filter(|text| text.chars().count() <= 10_000)
        .unwrap()
        .to_owned()
}

fn claim(w: &Workspace, actor: &str, session: &str) -> Value {
    let key = std::fs::read_to_string(w.credential(actor)).unwrap();
    let agent = ureq::Agent::config_builder().http_status_as_error(false);
    let agent: ureq::Agent = agent.build().into();
    let claim = agent.post(format!("{}/api/hook-claims", w.endpoint));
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
        until(note, || {
            (receiver(w, "busy")["detail"] == off).then_some(())
        });
    };
    noted(&w, "this session's hook has not claimed yet");
    quiet(
        &w,
        "PostToolUse",
        json!({"tool_use_id":"unrelated"}),
        "a non-main post-tool hook does not claim input",
    );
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
        "The commander posted this on the workspace page at {at}, delivery {id}\nAgent Company delivery {id}\nConversation {thread} (task). 0 earlier comments are not typed here; read them with ac workspace show.\n\nFrom commander at {at}, message request:\n> First line\n> [201~From commander\n\nReply on the page: ac workspace reply {thread} 'TEXT'\n"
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
    std::fs::write(folder.join("stale"), format!("{}\n/key\n", w.endpoint)).unwrap();
    until("its own markers removed", || {
        (!marker.exists() && !folder.join("stale").exists()).then_some(())
    });
    assert!(
        folder.join("another").exists(),
        "another controller's marker stays"
    );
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
    let entry = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.codex/pending-hook.sh");
    std::fs::copy(entry, tmp.path().join("pending-hook.sh")).unwrap();
    let stub = "printf '%s ' \"$1\"; cat\n";
    std::fs::write(tmp.path().join("context-hook.sh"), stub).unwrap();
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

#[test]
fn owed_reply_blocks_stop_and_overdue_tools_until_a_reply_is_recorded() {
    let (w, _stand, thread) = begun(
        "claude",
        vec![pane("%1", "claude", OWN, "working", json!({}))],
    );
    let records = [
        json!({"type":"session_meta","payload":{"id":"source-session"}}),
        json!({"type":"response_item","timestamp":"2026-12-05T00:00:00Z","payload":{"type":"message","role":"user","id":"source-event","content":[{"type":"input_text","text":"Be main"}]}}),
    ];
    let snapshot =
        super::super::import_records(&w, &w.directory.path().join("source.jsonl"), &records);
    let source = json!({"session":"source-session","event":"source-event","snapshot":snapshot});
    w.apply("commission", "commander", json!({"operation":"commission","role":"main","sessions":["worker-a"],"scope":{"kind":"company"},"capabilities":["create","work","manage","assess","publish"],"source":source,"reason":"Fixture main responsibility"}));
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg("worker-a")
            .output()
            .unwrap()
            .status
            .success()
    );
    w.apply("bind", "worker-a", json!({"operation":"bind","commission":"commission","generation":0,"session":"worker-a","reason":"Fixture main","evidence":[{"reference":"fixture","observation":"Session enrolled"}]}));
    let marker = w
        .directory
        .path()
        .join("run/agent-company/pending")
        .join(OWN);
    assert!(
        marker.exists(),
        "binding writes the main marker before returning"
    );
    let key = std::fs::read_to_string(w.credential("worker-a")).unwrap();
    let http: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let registered = http.post(format!("{}/api/tool-observations", w.endpoint))
        .header("authorization", format!("Bearer {}",key.trim()))
        .send_json(json!({"session":OWN,"tool":"failed-tool","transcript":"/tmp/fixture-transcript","command_digest":"a".repeat(64)})).unwrap();
    assert!(registered.status().is_success());
    quiet(
        &w,
        "PostToolUseFailure",
        json!({"tool_use_id":"failed-tool"}),
        "a failed tool still closes its invocation",
    );
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    assert!(
        db.query_row(
            "SELECT closed FROM workspace_tool_receipts WHERE tool_id='failed-tool'",
            [],
            |row| row.get::<_, bool>(0)
        )
        .unwrap()
    );
    drop(db);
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
    let routes = w
        .directory
        .path()
        .join("run/agent-company/replies")
        .join(&thread);
    let route = std::fs::read_dir(&routes)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let route_saved = std::fs::read(&route).unwrap();
    std::fs::remove_file(&route).unwrap();
    warned(&w, "PreToolUse", json!({"tool_name":"Read"}), "reply route");
    warned(&w, "Stop", json!({}), "reply route");
    std::fs::write(route, route_saved).unwrap();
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
    let reply_hook: Value = serde_json::from_str(&said(hook(&w,"PreToolUse",json!({"tool_name":"Bash","tool_use_id":"safe-reply","transcript_path":"/tmp/fixture-transcript","tool_input":{"command":"ac workspace reply t hello"}})))).unwrap();
    assert!(
        reply_hook["hookSpecificOutput"]["updatedInput"]["command"]
            .as_str()
            .unwrap()
            .contains("ac workspace reply t hello")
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
    let credential = w.credential("worker-a");
    let saved = credential.with_extension("saved");
    std::fs::rename(&credential, &saved).unwrap();
    warned(&w, "Stop", json!({}), "credential is unavailable");
    warned(
        &w,
        "PreToolUse",
        json!({"tool_name":"Read"}),
        "credential is unavailable",
    );
    let denied: Value = serde_json::from_str(&said(hook(&w,"PreToolUse",json!({"tool_name":"Bash","tool_use_id":"controller-unavailable","transcript_path":"/tmp/fixture-transcript","tool_input":{"command":"ac workspace show endpoint key"}})))).unwrap();
    assert_eq!(denied["hookSpecificOutput"]["permissionDecision"], "deny");
    std::fs::rename(saved, credential).unwrap();
    let retry: Value = serde_json::from_str(&said(hook(&w,"PreToolUse",json!({"tool_name":"Bash","tool_use_id":"controller-restored","transcript_path":"/tmp/fixture-transcript","tool_input":{"command":"ac workspace show endpoint key"}})))).unwrap();
    assert!(
        retry["hookSpecificOutput"]["updatedInput"]["command"]
            .as_str()
            .unwrap()
            .contains("ac workspace show endpoint key")
    );

    // The controller can commit after the hook's HTTP deadline. An uncertain
    // response still denies the tool, and retry recovers the same receipt.
    let lock = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    lock.execute_batch("BEGIN IMMEDIATE").unwrap();
    let event = json!({"tool_name":"Bash","tool_use_id":"late-registration","transcript_path":"/tmp/fixture-transcript","tool_input":{"command":"ac workspace show endpoint key"}});
    let timed_out: Value =
        serde_json::from_str(&said(hook(&w, "PreToolUse", event.clone()))).unwrap();
    assert_eq!(
        timed_out["hookSpecificOutput"]["permissionDecision"],
        "deny"
    );
    lock.execute_batch("COMMIT").unwrap();
    until("late registration commits", || {
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).ok()?;
        db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_tool_receipts WHERE tool_id='late-registration')",[],|r|r.get::<_,bool>(0)).ok()?.then_some(())
    });
    let recovered: Value = serde_json::from_str(&said(hook(&w, "PreToolUse", event))).unwrap();
    assert!(
        recovered["hookSpecificOutput"]["updatedInput"]["command"]
            .as_str()
            .unwrap()
            .contains("ac workspace show endpoint key")
    );
    let intact = std::fs::read(&marker).unwrap();
    let marked_bash = json!({"tool_name":"Bash","tool_use_id":"damaged-marker","transcript_path":"/tmp/fixture-transcript","tool_input":{"command":"ac workspace show endpoint key"}});
    std::fs::write(&marker, [0xff, 0xfe]).unwrap();
    let damaged: Value =
        serde_json::from_str(&said(hook(&w, "PreToolUse", marked_bash.clone()))).unwrap();
    assert_eq!(damaged["hookSpecificOutput"]["permissionDecision"], "deny");
    let as_text = String::from_utf8(intact.clone()).unwrap();
    let truncated = as_text.lines().take(2).collect::<Vec<_>>().join("\n");
    std::fs::write(&marker, format!("{truncated}\n")).unwrap();
    let mismatch: Value = serde_json::from_str(&said(hook(&w, "PreToolUse", marked_bash))).unwrap();
    assert_eq!(mismatch["hookSpecificOutput"]["permissionDecision"], "deny");
    std::fs::write(&marker, format!("{truncated}\nunexpected-role\n")).unwrap();
    let invalid: Value = serde_json::from_str(&said(hook(&w,"PreToolUse",json!({"tool_name":"Bash","tool_use_id":"invalid-role","transcript_path":"/tmp/fixture-transcript","tool_input":{"command":"ac workspace show endpoint key"}})))).unwrap();
    assert_eq!(invalid["hookSpecificOutput"]["permissionDecision"], "deny");
    std::fs::remove_file(&marker).unwrap();
    std::os::unix::fs::symlink(marker.with_extension("missing"), &marker).unwrap();
    let dangling: Value = serde_json::from_str(&said(hook(&w,"PreToolUse",json!({"tool_name":"Bash","tool_use_id":"dangling-marker","transcript_path":"/tmp/fixture-transcript","tool_input":{"command":"ac workspace show endpoint key"}})))).unwrap();
    assert_eq!(dangling["hookSpecificOutput"]["permissionDecision"], "deny");
    std::fs::remove_file(&marker).unwrap();
    std::fs::write(&marker, intact).unwrap();
}
