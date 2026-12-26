use super::{OWN, age_reply, begun, bind_main, handed, hook_in, pane, said, sql};
use serde_json::{Value, json};
use std::path::Path;

pub(super) fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
    }
}

pub(super) fn age(runtime: &Path) {
    age_file(&runtime.join("agent-company/reply-fault").join(OWN));
}

pub(super) fn age_file(memory: &Path) {
    let aged: String = std::fs::read_to_string(memory)
        .unwrap()
        .lines()
        .map(|line| {
            let mut words = line.splitn(4, ' ');
            let [channel, kind, seen, detail] = [(); 4].map(|()| words.next().unwrap());
            let quiet = seen.trim_end_matches('+');
            let mark = &seen[quiet.len()..];
            let seen = quiet.parse::<u64>().unwrap() - 600;
            format!("{channel} {kind} {seen}{mark} {detail}\n")
        })
        .collect();
    std::fs::write(memory, aged).unwrap();
}

pub(super) fn told(output: &str) -> Option<String> {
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
    let route = |root: &Path, thread: &str| root.join("agent-company/replies").join(thread);
    let publish = |root: &Path, thread: &str| {
        copy_dir(&run.join("replies").join(thread), &route(root, thread));
    };
    let runtime = |name: &str| {
        let root = w.directory.path().join(name);
        let pending = root.join("agent-company/pending");
        std::fs::create_dir_all(&pending).unwrap();
        std::fs::copy(run.join("pending").join(OWN), pending.join(OWN)).unwrap();
        publish(&root, &good);
        root
    };
    let partial = runtime("partial");
    let call = |event: &str, more: Value| said(hook_in(&w, event, more, &partial));
    let read = json!({"tool_name":"Read","tool_input":{}});
    let first = call("PreToolUse", read.clone());
    let output: Value = serde_json::from_str(&first).unwrap();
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
    publish(&partial, &held);
    assert!(told(&call("PreToolUse", read.clone())).is_none());
    age(&partial);
    assert!(told(&call("PreToolUse", read.clone())).is_none());
    std::fs::remove_dir_all(route(&partial, &held)).unwrap();
    assert!(told(&call("PreToolUse", read)).is_some_and(|m| m.contains(&held)));
    let racing = runtime("racing");
    let children: Vec<_> = (0..6)
        .map(|_| hook_in(&w, "PreToolUse", json!({"tool_name":"Read"}), &racing))
        .collect();
    let notices = children.into_iter().filter_map(|c| told(&said(c))).count();
    assert_eq!(notices, 1, "concurrent hooks tell one new fault once");
}

#[test]
fn marker_and_outage_faults_are_told_once_per_channel_and_again_after_a_recovery() {
    let (w, _stand, thread) = begun("claude", vec![]);
    bind_main(&w);
    let run = w.directory.path().join("run/agent-company");
    let partial = w.directory.path().join("partial");
    let marker = partial.join("agent-company/pending").join(OWN);
    std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
    let good = std::fs::read(run.join("pending").join(OWN)).unwrap();
    copy_dir(
        &run.join("replies").join(&thread),
        &partial.join("agent-company/replies").join(&thread),
    );
    let call = |event: &str, more: Value| said(hook_in(&w, event, more, &partial));
    let tool = || call("PreToolUse", json!({"tool_name":"Read"}));
    let unreadable = || {
        std::fs::create_dir(&marker).unwrap();
        let output = tool();
        std::fs::remove_dir(&marker).unwrap();
        told(&output)
    };
    let marker_told = |notice: Option<String>| {
        assert!(notice.is_some_and(|m| m.contains("marker is unreadable")));
    };
    marker_told(unreadable());
    assert!(unreadable().is_none(), "the same marker fault is told once");
    std::fs::write(&marker, good).unwrap();
    assert!(told(&tool()).is_none(), "a readable marker is quiet");
    age(&partial);
    let _ = tool();
    std::fs::remove_file(&marker).unwrap();
    marker_told(unreadable());

    let missing = partial.join("missing");
    let outage = format!("{}\n{}\nmain\n", w.endpoint, missing.display());
    std::fs::write(&marker, outage).unwrap();
    let stop = |active| call("Stop", json!({"stop_hook_active":active}));
    let first_stop = stop(false);
    assert!(
        told(&first_stop).is_some_and(|m| m.contains("Reply check skipped")),
        "{first_stop}"
    );
    std::fs::write(&missing, "invalid").unwrap();
    let first_tool = tool();
    assert!(
        told(&first_tool).is_some_and(|m| m.contains("HTTP 401")),
        "a Stop outage must not silence the tool channel: {first_tool}"
    );
    std::fs::remove_file(&missing).unwrap();
    assert!(
        told(&stop(false)).is_none(),
        "a changed tool outage must not erase the Stop channel's saved outage"
    );
    assert_eq!(stop(true), "", "a Stop continuation carries no notice");
    let after_continuation = tool();
    assert!(
        told(&after_continuation).is_some_and(|m| m.contains("Reply check skipped")),
        "a continuation must not consume the tool channel's first notice: {after_continuation}"
    );
}

#[test]
fn ending_a_session_removes_only_its_fault_state() {
    use sha2_10::{Digest, Sha256};
    let (w, _stand, _thread) = begun("codex", vec![]);
    let source = w.show()["comments"][0]["source"].clone();
    for id in ["worker-a", "automat"] {
        w.apply(
            &format!("grant-{id}"),
            "commander",
            json!({"operation":"grant","session":id,"scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Fixture execution authority"}),
        );
    }
    bind_main(&w);
    let runtime = w.directory.path().join("run/agent-company");
    let sessions = ["thread-worker-a", "thread-automat", "thread-other"];
    let state = |session: &str| {
        let launcher = format!("{:x}", Sha256::digest(session.as_bytes()));
        ["reply-fault", "reply-error", "reply-stop", "reply-hint"]
            .map(|dir| runtime.join(dir).join(session))
            .into_iter()
            .chain([runtime.join("context-fault").join(launcher).join("place")])
    };
    for file in sessions.into_iter().flat_map(state) {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "state").unwrap();
    }
    let left = || sessions.map(|session| state(session).filter(|file| file.exists()).count());
    let revoke = |grant: &str| {
        let ended = json!({"operation":"revoke","grant":grant,"reason":"The worker session ended"});
        w.apply(&format!("revoke-{grant}"), "commander", ended);
    };
    revoke("grant-worker-a");
    assert_eq!(left(), [5, 5, 5], "still main");
    w.apply(
        "rotate-main",
        "commander",
        json!({"operation":"revoke_commission","commission":"commission","reason":"Rotate main"}),
    );
    assert_eq!(left(), [0, 5, 5]);
    revoke("grant-automat");
    assert_eq!(left(), [0, 0, 5]);
}
