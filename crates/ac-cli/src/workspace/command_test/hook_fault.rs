use super::{OWN, age_reply, begun, bind_main, handed, hook_in, pane, said, sql};
use serde_json::{Value, json};

pub(super) fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
    }
}

pub(super) fn age(runtime: &std::path::Path) {
    let memory = runtime.join("agent-company/reply-fault").join(OWN);
    let aged: String = std::fs::read_to_string(&memory)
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
    copy_dir(
        &run.join("replies").join(&held),
        &partial.join("agent-company/replies").join(&held),
    );
    assert!(told(&call("PreToolUse", read.clone())).is_none());
    std::fs::remove_dir_all(partial.join("agent-company/replies").join(&held)).unwrap();
    assert!(
        told(&call("PreToolUse", read.clone())).is_none(),
        "a break within the quiet time is the same fault"
    );
    copy_dir(
        &run.join("replies").join(&held),
        &partial.join("agent-company/replies").join(&held),
    );
    age(&partial);
    assert!(told(&call("PreToolUse", read.clone())).is_none());
    std::fs::remove_dir_all(partial.join("agent-company/replies").join(&held)).unwrap();
    assert!(told(&call("PreToolUse", read)).is_some_and(|m| m.contains(&held)));
    let racing = w.directory.path().join("racing");
    std::fs::create_dir_all(racing.join("agent-company/pending")).unwrap();
    std::fs::copy(
        run.join("pending").join(OWN),
        racing.join("agent-company/pending").join(OWN),
    )
    .unwrap();
    copy_dir(
        &run.join("replies").join(&good),
        &racing.join("agent-company/replies").join(&good),
    );
    let children: Vec<_> = (0..6)
        .map(|_| hook_in(&w, "PreToolUse", json!({"tool_name":"Read"}), &racing))
        .collect();
    let notices = children.into_iter().filter_map(|c| told(&said(c))).count();
    assert_eq!(notices, 1, "concurrent hooks tell one new fault once");
}

#[test]
fn stop_and_tool_outage_notices_are_separate_and_continuation_is_quiet() {
    let (w, _stand, _thread) = begun(
        "claude",
        vec![pane("%1", "claude", OWN, "working", json!({}))],
    );
    bind_main(&w);
    let partial = w.directory.path().join("down");
    let pending = partial.join("agent-company/pending");
    std::fs::create_dir_all(&pending).unwrap();
    std::fs::write(
        pending.join(OWN),
        format!(
            "{}\n{}\nmain\n",
            w.endpoint,
            partial.join("missing").display()
        ),
    )
    .unwrap();
    let call = |event: &str, more: Value| said(hook_in(&w, event, more, &partial));
    let stop = || call("Stop", json!({"stop_hook_active":false}));
    let tool = || call("PreToolUse", json!({"tool_name":"Read"}));
    let missing = partial.join("missing");
    let first_stop = stop();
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
    assert!(told(&tool()).is_none(), "same tool outage is quiet");
    std::fs::remove_file(&missing).unwrap();
    assert!(
        told(&stop()).is_none(),
        "a changed tool outage must not erase the Stop channel's saved outage"
    );
    assert_eq!(
        call("Stop", json!({"stop_hook_active":true})),
        "",
        "a Stop continuation carries no repeated fault notice"
    );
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
    let dirs = ["reply-fault", "reply-error", "reply-stop", "reply-hint"];
    let sessions = ["thread-worker-a", "thread-automat", "thread-other"];
    for dir in dirs {
        std::fs::create_dir_all(runtime.join(dir)).unwrap();
        for session in sessions {
            std::fs::write(runtime.join(dir).join(session), "state").unwrap();
        }
    }
    let key = |session: &str| format!("{:x}", Sha256::digest(session.as_bytes()));
    for session in sessions {
        let dir = runtime.join("context-fault").join(key(session));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("place"), "fault").unwrap();
    }
    w.apply(
        "revoke-a",
        "commander",
        json!({"operation":"revoke","grant":"grant-worker-a","reason":"The worker session ended"}),
    );
    for dir in dirs {
        assert!(
            runtime.join(dir).join("thread-worker-a").exists(),
            "still main: {dir}"
        );
        assert!(runtime.join(dir).join("thread-other").exists(), "{dir}");
    }
    assert!(
        runtime
            .join("context-fault")
            .join(key("thread-worker-a"))
            .exists()
    );
    w.apply(
        "rotate-main",
        "commander",
        json!({"operation":"revoke_commission","commission":"commission","reason":"Rotate main"}),
    );
    for dir in dirs {
        assert!(!runtime.join(dir).join("thread-worker-a").exists(), "{dir}");
        assert!(runtime.join(dir).join("thread-automat").exists(), "{dir}");
        assert!(runtime.join(dir).join("thread-other").exists(), "{dir}");
    }
    assert!(
        !runtime
            .join("context-fault")
            .join(key("thread-worker-a"))
            .exists()
    );
    w.apply(
        "revoke-automat",
        "commander",
        json!({"operation":"revoke","grant":"grant-automat","reason":"The worker session ended"}),
    );
    for dir in dirs {
        assert!(!runtime.join(dir).join("thread-automat").exists(), "{dir}");
        assert!(runtime.join(dir).join("thread-other").exists(), "{dir}");
    }
    assert!(
        !runtime
            .join("context-fault")
            .join(key("thread-automat"))
            .exists()
    );
    assert!(
        runtime
            .join("context-fault")
            .join(key("thread-other"))
            .exists()
    );
}

#[test]
fn an_unreadable_marker_is_told_again_after_a_successful_check_between() {
    let (w, _stand, _good) = begun(
        "claude",
        vec![pane("%1", "claude", OWN, "working", json!({}))],
    );
    bind_main(&w);
    let run = w.directory.path().join("run/agent-company");
    let partial = w.directory.path().join("marker");
    let marker = partial.join("agent-company/pending").join(OWN);
    std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
    let good = std::fs::read(run.join("pending").join(OWN)).unwrap();
    for entry in std::fs::read_dir(run.join("replies")).unwrap() {
        let entry = entry.unwrap();
        copy_dir(
            &entry.path(),
            &partial
                .join("agent-company/replies")
                .join(entry.file_name()),
        );
    }
    let call = || {
        said(hook_in(
            &w,
            "PreToolUse",
            json!({"tool_name":"Read"}),
            &partial,
        ))
    };
    let broken = || {
        let _ = std::fs::remove_file(&marker);
        std::fs::create_dir_all(&marker).unwrap();
    };
    let restored = || {
        let _ = std::fs::remove_dir_all(&marker);
        std::fs::write(&marker, &good).unwrap();
    };
    broken();
    assert!(
        told(&call()).is_some_and(|m| m.contains("marker is unreadable")),
        "first marker fault is told"
    );
    assert!(
        told(&call()).is_none(),
        "the same marker fault is told once"
    );
    restored();
    let quiet = call();
    assert!(
        told(&quiet).is_none(),
        "a readable marker is quiet: {quiet}"
    );
    broken();
    assert!(
        told(&call()).is_none(),
        "a break within the quiet time is the same fault"
    );
    restored();
    age(&partial);
    let _ = call();
    broken();
    assert!(
        told(&call()).is_some_and(|m| m.contains("marker is unreadable")),
        "a second marker fault after recovery is told again"
    );
}
