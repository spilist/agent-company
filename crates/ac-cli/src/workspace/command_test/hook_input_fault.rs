use super::{OWN, begun, check_warning, hook_fault::told, hook_in, said};
use serde_json::{Value, json};
use std::{
    io::Write,
    net::TcpListener,
    sync::{
        Arc,
        atomic::{AtomicU16, AtomicUsize, Ordering},
    },
    time::Duration,
};

const HANG: u16 = 0;

fn controller_whose_claims_answer(status: Arc<AtomicU16>, claims: Arc<AtomicUsize>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}/agent-company", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let (status, claims) = (status.clone(), claims.clone());
            std::thread::spawn(move || {
                let mut stream = stream.unwrap();
                let (head, _) = crate::delivery::whole_request(&mut stream).unwrap();
                let (status, body) = if head.contains("/api/hook-claims ") {
                    claims.fetch_add(1, Ordering::SeqCst);
                    (status.load(Ordering::SeqCst), r#"{"text":null}"#)
                } else {
                    (200, r#"{"owed":[]}"#)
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
    let endpoint = controller_whose_claims_answer(answer.clone(), claims.clone());
    let runtime = w.directory.path().join("slow");
    let folder = runtime.join("agent-company");
    std::fs::create_dir_all(folder.join("pending")).unwrap();
    let key = runtime.join("key");
    std::fs::write(&key, "fixture").unwrap();
    let marker = format!("{endpoint}\n{}\nmain\n", key.display());
    std::fs::write(folder.join("pending").join(OWN), marker).unwrap();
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
    let aged: String = std::fs::read_to_string(&memory)
        .unwrap()
        .lines()
        .map(|line| match line.strip_prefix("last input ") {
            Some(at) => format!("last input {}\n", at.parse::<u64>().unwrap() - 600),
            None => format!("{line}\n"),
        })
        .collect();
    std::fs::write(&memory, aged).unwrap();
    assert_eq!(tool(200), "");
    assert_eq!(std::fs::read_to_string(&memory).unwrap(), "");
    assert!(told(&tool(HANG)).is_some(), "a recurrence is told");
    assert!(told(&tool(409)).is_some_and(|text| text.contains("HTTP 409")));
    assert_eq!(tool(409), "");
    assert_eq!(tool(200), "");
    assert!(told(&tool(409)).is_some_and(|text| text.contains("HTTP 409")));
}
