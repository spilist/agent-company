use super::{
    OWN, begun, check_warning,
    hook_fault::{age, copy_dir, told},
    hook_in, said,
};

use serde_json::{Value, json};
use std::{
    io::Write,
    net::TcpListener,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU16, AtomicUsize, Ordering},
    },
    time::Duration,
};

const HANG: u16 = 0;

fn controller_whose_claims_answer(
    status: Arc<AtomicU16>,
    claims: Arc<AtomicUsize>,
    replies: Arc<AtomicU16>,
) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}/agent-company", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let (status, claims, replies) = (status.clone(), claims.clone(), replies.clone());
            std::thread::spawn(move || {
                let mut stream = stream.unwrap();
                let (head, _) = crate::delivery::whole_request(&mut stream).unwrap();
                let (status, body) = if head.contains("/api/hook-claims ") {
                    claims.fetch_add(1, Ordering::SeqCst);
                    (status.load(Ordering::SeqCst), r#"{"text":null}"#)
                } else {
                    (replies.load(Ordering::SeqCst), r#"{"owed":[]}"#)
                };
                if status == HANG {
                    std::thread::sleep(Duration::from_secs(4));
                    return;
                }
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
            });
        }
    });
    endpoint
}

#[test]
fn a_failing_input_check_is_told_once_and_again_only_after_recovery() {
    let (w, _stand, _thread) = begun("claude", vec![]);
    let answer = Arc::new(AtomicU16::new(HANG));
    let claims = Arc::new(AtomicUsize::new(0));
    let replies = Arc::new(AtomicU16::new(200));
    let endpoint = controller_whose_claims_answer(answer.clone(), claims.clone(), replies);
    let (runtime, folder) = slow_runtime(&w, &endpoint);
    let call = |status, event: &str, more: Value| {
        answer.store(status, Ordering::SeqCst);
        let before = claims.load(Ordering::SeqCst);
        let output = said(hook_in(&w, event, more, &runtime));
        let sent = claims.load(Ordering::SeqCst) - before;
        assert_eq!(sent, 1, "an uncertain claim is never sent again");
        output
    };
    let tool = |status| call(status, "PostToolBatch", json!({}));
    let first = tool(HANG);
    assert!(
        told(&first).is_some_and(|text| text.contains("Workspace input check failed.")),
        "{first}"
    );
    for status in [HANG, 200, HANG, 200, HANG] {
        assert_eq!(tool(status), "", "the same slow controller, {status}");
    }
    let active = |active| json!({"stop_hook_active": active});
    answer.store(HANG, Ordering::SeqCst);
    let stop = hook_in(&w, "Stop", active(false), &runtime);
    check_warning(stop, "Workspace input check failed.");
    assert_eq!(call(HANG, "Stop", active(true)), "");
    assert_eq!(call(HANG, "Stop", active(false)), "");
    let memory = folder.join("reply-fault").join(OWN);
    age(&runtime);
    assert_eq!(tool(200), "");
    assert_eq!(std::fs::read_to_string(&memory).unwrap(), "");
    assert!(told(&tool(HANG)).is_some(), "a recurrence is told");
    assert!(told(&tool(409)).is_some_and(|text| text.contains("HTTP 409")));
    for status in [200, 409, HANG, 409, 200, 409] {
        assert_eq!(tool(status), "", "faults already told, {status}");
    }
    age(&runtime);
    assert_eq!(tool(200), "");
    assert!(told(&tool(409)).is_some_and(|text| text.contains("HTTP 409")));
}

fn slow_runtime(w: &super::super::Workspace, endpoint: &str) -> (PathBuf, PathBuf) {
    let runtime = w.directory.path().join("slow");
    let folder = runtime.join("agent-company");
    std::fs::create_dir_all(folder.join("pending")).unwrap();
    let key = runtime.join("key");
    std::fs::write(&key, "fixture").unwrap();
    let marker = format!("{endpoint}\n{}\nmain\n", key.display());
    std::fs::write(folder.join("pending").join(OWN), marker).unwrap();
    (runtime, folder)
}

#[test]
fn a_timed_out_reply_check_takes_no_extra_turn_at_stop() {
    let (w, _stand, _thread) = begun("claude", vec![]);
    let replies = Arc::new(AtomicU16::new(HANG));
    let endpoint = controller_whose_claims_answer(
        Arc::new(AtomicU16::new(200)),
        Arc::new(AtomicUsize::new(0)),
        replies.clone(),
    );
    let (runtime, _) = slow_runtime(&w, &endpoint);
    let stop = || hook_in(&w, "Stop", json!({"stop_hook_active":false}), &runtime);
    check_warning(stop(), "Reply check skipped.");
    assert_eq!(said(stop()), "", "the same slow controller");
    replies.store(409, Ordering::SeqCst);
    let refused: Value = serde_json::from_str(&said(stop())).unwrap();
    assert_eq!(refused["decision"], "block", "other failures are unchanged");
    replies.store(200, Ordering::SeqCst);
    assert_eq!(said(stop()), "");
    for status in [HANG, 409] {
        replies.store(status, Ordering::SeqCst);
        assert_eq!(said(stop()), "", "already told, {status}");
    }
}

#[test]
fn the_stop_limit_is_told_once_for_each_unanswered_message() {
    let (w, _stand, thread) = begun("claude", vec![]);
    super::bind_main(&w);
    let _ = super::handed(&w);
    let stop = |active: bool| said(super::hook(&w, "Stop", json!({"stop_hook_active":active})));
    let limit = |output: &str| told(output).is_some_and(|m| m.contains("Stop limit reached"));
    let blocks = |active: bool| {
        let output: Value = serde_json::from_str(&stop(active)).unwrap();
        assert_eq!(output["decision"], "block", "{output}");
    };
    for active in [false, true, true] {
        blocks(active);
    }
    assert!(limit(&stop(true)), "the limit is told");
    assert_eq!(stop(true), "");
    assert_eq!(stop(false), "", "a new turn with the same unanswered set");
    super::say(&w, "commander", &thread, "another");
    for active in [false, true, true] {
        blocks(active);
    }
    assert!(limit(&stop(true)), "a new unanswered message is told again");
    assert_eq!(stop(true), "");
}

#[test]
fn a_refusal_alternating_with_successes_is_told_once() {
    let (w, _stand, _thread) = begun("claude", vec![]);
    let answer = Arc::new(AtomicU16::new(409));
    let endpoint = controller_whose_claims_answer(
        answer.clone(),
        Arc::new(AtomicUsize::new(0)),
        Arc::new(AtomicU16::new(200)),
    );
    let (runtime, _) = slow_runtime(&w, &endpoint);
    let call = |status| {
        answer.store(status, Ordering::SeqCst);
        said(hook_in(&w, "PostToolBatch", json!({}), &runtime))
    };
    assert!(told(&call(409)).is_some_and(|text| text.contains("HTTP 409")));
    for status in [200, 409, 200, 409] {
        assert_eq!(call(status), "", "{status}");
    }
}

#[test]
fn a_shrunk_and_restored_unanswered_set_does_not_name_the_limit_again() {
    let (mut w, _stand, good) = begun("claude", vec![]);
    super::bind_main(&w);
    w.apply("second", "commander", json!({"operation":"open","title":"Second","body":"Body","requirements":"x","session":"worker-a","consumer":"commander"}));
    w.stop();
    w.start();
    let _ = super::handed(&w);
    let other = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_str().unwrap().to_owned())
        .find(|id| *id != good)
        .unwrap();
    let run = w.directory.path().join("run/agent-company");
    let partial = w.directory.path().join("shrinking");
    std::fs::create_dir_all(partial.join("agent-company/pending")).unwrap();
    std::fs::copy(
        run.join("pending").join(OWN),
        partial.join("agent-company/pending").join(OWN),
    )
    .unwrap();
    let route = |thread: &str| {
        copy_dir(
            &run.join("replies").join(thread),
            &partial.join("agent-company/replies").join(thread),
        );
    };
    let stop = || {
        said(hook_in(
            &w,
            "Stop",
            json!({"stop_hook_active":false}),
            &partial,
        ))
    };
    let limit = |output: &str| told(output).is_some_and(|m| m.contains("Stop limit reached"));
    let blocks = || {
        for _ in 0..3 {
            let output: Value = serde_json::from_str(&stop()).unwrap();
            assert_eq!(output["decision"], "block", "{output}");
        }
    };
    route(&good);
    route(&other);
    blocks();
    assert!(limit(&stop()));
    std::fs::remove_dir_all(partial.join("agent-company/replies").join(&other)).unwrap();
    blocks();
    let shrunk = stop();
    assert!(!limit(&shrunk), "{shrunk}");
    route(&other);
    blocks();
    assert_eq!(stop(), "", "every message here was already named");
}

#[test]
fn a_refusal_back_long_after_a_quick_success_is_told_again() {
    let (w, _stand, _thread) = begun("claude", vec![]);
    let answer = Arc::new(AtomicU16::new(409));
    let endpoint = controller_whose_claims_answer(
        answer.clone(),
        Arc::new(AtomicUsize::new(0)),
        Arc::new(AtomicU16::new(200)),
    );
    let (runtime, _) = slow_runtime(&w, &endpoint);
    let call = |status| {
        answer.store(status, Ordering::SeqCst);
        said(hook_in(&w, "PostToolBatch", json!({}), &runtime))
    };
    assert!(told(&call(409)).is_some());
    assert_eq!(call(200), "");
    age(&runtime);
    assert!(told(&call(409)).is_some_and(|text| text.contains("HTTP 409")));
    age(&runtime);
    assert_eq!(
        call(409),
        "",
        "a fault with no success since is the same one"
    );
}

#[test]
fn a_warning_nobody_read_is_told_by_the_next_hook() {
    let (w, _stand, _thread) = begun("claude", vec![]);
    let endpoint = controller_whose_claims_answer(
        Arc::new(AtomicU16::new(409)),
        Arc::new(AtomicUsize::new(0)),
        Arc::new(AtomicU16::new(200)),
    );
    let (runtime, _) = slow_runtime(&w, &endpoint);
    let call = || hook_in(&w, "PostToolBatch", json!({}), &runtime);
    let mut unread = call();
    drop(unread.stdout.take());
    assert!(!unread.wait().unwrap().success());
    assert!(told(&said(call())).is_some_and(|text| text.contains("HTTP 409")));
    assert_eq!(said(call()), "");
}

#[path = "hook_launcher.rs"]
mod launched;
