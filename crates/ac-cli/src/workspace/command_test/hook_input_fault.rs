use super::{
    OWN, begun, check_warning,
    hook_fault::{age, copy_dir, told},
    hook_in, said,
};

use serde_json::{Value, json};
use std::{
    io::Write,
    net::TcpListener,
    path::{Path, PathBuf},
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
fn a_failing_input_or_reply_check_is_told_once_and_again_only_after_recovery() {
    let (w, _stand, _thread) = begun("claude", vec![]);
    let answer = Arc::new(AtomicU16::new(HANG));
    let claims = Arc::new(AtomicUsize::new(0));
    let replies = Arc::new(AtomicU16::new(200));
    let endpoint = controller_whose_claims_answer(answer.clone(), claims.clone(), replies.clone());
    let (runtime, folder) = slow_runtime(&w, &endpoint, "slow");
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
    answer.store(409, Ordering::SeqCst);
    let mut unread = hook_in(&w, "PostToolBatch", json!({}), &runtime);
    drop(unread.stdout.take());
    assert!(!unread.wait().unwrap().success());
    assert!(told(&tool(409)).is_some_and(|text| text.contains("HTTP 409")));
    assert_eq!(tool(409), "");

    answer.store(200, Ordering::SeqCst);
    let stop = |status| {
        replies.store(status, Ordering::SeqCst);
        hook_in(&w, "Stop", active(false), &runtime)
    };
    check_warning(stop(HANG), "Reply check skipped.");
    assert_eq!(said(stop(HANG)), "", "the same slow controller");
    let refused: Value = serde_json::from_str(&said(stop(409))).unwrap();
    assert_eq!(refused["decision"], "block", "other failures are unchanged");
    for status in [200, HANG, 409] {
        assert_eq!(said(stop(status)), "", "already told, {status}");
    }
    age(&runtime);
    assert_eq!(said(stop(200)), "");
    check_warning(stop(HANG), "Reply check skipped.");
}

fn slow_runtime(w: &super::super::Workspace, endpoint: &str, name: &str) -> (PathBuf, PathBuf) {
    let runtime = w.directory.path().join(name);
    let folder = runtime.join("agent-company");
    std::fs::create_dir_all(folder.join("pending")).unwrap();
    let key = runtime.join("key");
    std::fs::write(&key, "fixture").unwrap();
    let marker = format!("{endpoint}\n{}\nmain\n", key.display());
    std::fs::write(folder.join("pending").join(OWN), marker).unwrap();
    (runtime, folder)
}

#[test]
fn the_stop_limit_is_told_once_for_each_unanswered_message() {
    let (mut w, _stand, good) = begun("claude", vec![]);
    super::bind_main(&w);
    let other = w.apply("second", "commander", json!({"operation":"open","title":"Second","body":"Body","requirements":"x","session":"worker-a","consumer":"commander"}));
    let other = other["result"]["object"].as_str().unwrap();
    w.stop();
    w.start();
    let _ = super::handed(&w);
    let run = w.directory.path().join("run/agent-company");
    let runtime = w.directory.path().join("shrinking");
    let partial = runtime.join("agent-company");
    std::fs::create_dir_all(partial.join("pending")).unwrap();
    let marker = |root: &Path| root.join("pending").join(OWN);
    std::fs::copy(marker(&run), marker(&partial)).unwrap();
    let route = |root: &Path, thread: &str| root.join("replies").join(thread);
    let publish = |thread: &str| copy_dir(&route(&run, thread), &route(&partial, thread));
    let stop = |active: bool| {
        let active = json!({"stop_hook_active":active});
        said(hook_in(&w, "Stop", active, &runtime))
    };
    let limit = |output: &str| told(output).is_some_and(|m| m.contains("Stop limit reached"));
    let blocks = || {
        for active in [false, true, true] {
            let output: Value = serde_json::from_str(&stop(active)).unwrap();
            assert_eq!(output["decision"], "block", "{output}");
        }
    };
    publish(&good);
    publish(other);
    blocks();
    assert!(limit(&stop(true)), "the limit is told");
    assert_eq!(stop(true), "");
    assert_eq!(stop(false), "", "a new turn with the same unanswered set");
    std::fs::remove_dir_all(route(&partial, other)).unwrap();
    blocks();
    let shrunk = stop(false);
    assert!(!limit(&shrunk), "{shrunk}");
    publish(other);
    blocks();
    assert_eq!(stop(false), "", "every message here was already named");
    super::say(&w, "commander", &good, "another");
    blocks();
    assert!(limit(&stop(true)), "a new unanswered message is told again");
    assert_eq!(stop(true), "");
}

#[path = "hook_launcher.rs"]
mod launched;
