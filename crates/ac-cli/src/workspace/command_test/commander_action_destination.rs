use super::*;
use std::{
    io::{BufRead, BufReader},
    net::TcpListener,
    sync::mpsc,
    time::Duration,
};

fn connect_recorder() -> (String, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (sender, lines) = mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming().map_while(std::result::Result::ok) {
            let mut line = String::new();
            let _ = BufReader::new(&stream).read_line(&mut line);
            let _ = sender.send(line.trim_end().to_owned());
        }
    });
    (url, lines)
}

#[test]
fn the_shipped_binary_sends_a_judgement_only_to_the_approved_destination() {
    assert!(cfg!(debug_assertions), "the claim is about a debug build");
    let (mut w, _stand, thread) = super::super::begun("claude", vec![]);
    super::super::bind_main(&w);
    w.apply(
        "setup-reply",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"Handled for the fixture."}),
    );
    import_vault(&w, "decisions", "OPENAI_API_KEY=test-secret-key\n");
    let retired = MockDecisions::start();
    let (proxy, connects) = connect_recorder();
    let root = w.directory.path();
    assert!(
        !root.join("decisions-url").exists(),
        "no receiver is installed"
    );
    fs::write(root.join("decisions-env-url"), &retired.url).unwrap();
    fs::write(root.join("decisions-proxy"), &proxy).unwrap();
    w.stop();
    w.start();
    let transcript = claude_transcript(
        &w,
        "destination.jsonl",
        &[("assistant", "Tailscale 접근 규칙에 한 줄을 추가해 주세요.")],
    );
    retired.push(0.0);
    let blocked = stop(&w, &transcript, "claude");
    assert_eq!(blocked["decision"], "block", "{blocked}");
    assert!(blocked["reason"].as_str().unwrap().contains(&thread));
    assert_eq!(
        connects.recv_timeout(Duration::from_secs(5)).unwrap(),
        "CONNECT api.openai.com:443 HTTP/1.1"
    );
    assert!(
        connects.recv_timeout(Duration::from_secs(1)).is_err(),
        "only one tunnel"
    );
    assert!(
        retired.requests().is_empty(),
        "neither test setting may redirect the shipped binary"
    );
}
