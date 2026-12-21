use super::*;

fn reads_fail_after_a_post(real: &str, offline: std::sync::Arc<std::sync::atomic::AtomicBool>) -> (String, std::sync::Arc<std::sync::atomic::AtomicBool>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let front = format!("http://{}/agent-company", listener.local_addr().unwrap());
    let back = real.trim_start_matches("http://").split('/').next().unwrap().to_owned();
    let posted = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let blind = posted.clone();
    let fired = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    std::thread::spawn(move || {
        for client in listener.incoming().flatten() {
            let offline = offline.clone();
            let (back, posted, fired) = (back.clone(), posted.clone(), fired.clone());
            std::thread::spawn(move || {
                let mut client = client;
                let mut raw = Vec::new();
                let mut byte = [0u8; 4096];
                let end = loop {
                    let n = client.read(&mut byte).unwrap_or(0);
                    if n == 0 { return; }
                    raw.extend_from_slice(&byte[..n]);
                    if let Some(at) = raw.windows(4).position(|w| w == b"\r\n\r\n") { break at + 4; }
                };
                let head = String::from_utf8_lossy(&raw[..end]).to_string();
                let length = head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap_or(0))).unwrap_or(0);
                while raw.len() < end + length {
                    let n = client.read(&mut byte).unwrap_or(0);
                    if n == 0 { break; }
                    raw.extend_from_slice(&byte[..n]);
                }
                let line = head.lines().next().unwrap_or("");
                if offline.load(std::sync::atomic::Ordering::SeqCst) || posted.load(std::sync::atomic::Ordering::SeqCst) && line.starts_with("GET") && line.contains("state?thread=") {
                    let _ = client.write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    return;
                }
                if line.starts_with("POST") && !fired.swap(true, std::sync::atomic::Ordering::SeqCst) { posted.store(true, std::sync::atomic::Ordering::SeqCst); }
                let kept: Vec<&str> = head.lines().filter(|l| !l.is_empty() && !l.to_ascii_lowercase().starts_with("connection:")).collect();
                let mut forward = kept.join("\r\n");
                forward.push_str("\r\nConnection: close\r\n\r\n");
                let mut upstream = std::net::TcpStream::connect(&back).unwrap();
                upstream.write_all(forward.as_bytes()).unwrap();
                upstream.write_all(&raw[end..]).unwrap();
                let mut answer = Vec::new();
                let _ = upstream.read_to_end(&mut answer);
                let _ = client.write_all(&answer);
            });
        }
    });
    (front, blind)
}

#[test]
fn a_publication_whose_read_back_fails_is_failed_on_the_endpoint_too() {
    check_unconfirmed_post(false);
}

#[test]
fn a_retry_whose_read_back_fails_is_failed_on_the_endpoint_too() {
    check_unconfirmed_post(true);
}

fn check_unconfirmed_post(retry: bool) {
    let f = fixture();
    let commit = format!("commit:{}", f.head);
    let peer = f.root.join("peer-store");
    std::fs::create_dir_all(&peer).unwrap();
    let args = ["codex", "--subject", commit.as_str(), "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-unread-after-post"];
    let offline = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(retry));
    let (front, unreadable) = reads_fail_after_a_post(&f.w.endpoint, offline.clone());
    if retry {
        let first = reviewer_at(&f, &peer, &front, &args);
        assert!(!first.status.success());
        assert!(String::from_utf8_lossy(&first.stdout).contains("실패 댓글 기록 실패"), "{first:?}");
        offline.store(false, std::sync::atomic::Ordering::SeqCst);
    }
    let blind = reviewer_at(&f, &peer, &front, &args);
    assert!(!blind.status.success() && blind.stdout.is_empty(), "no receipt may be issued");
    assert!(String::from_utf8_lossy(&blind.stderr).contains("확인하지 못함"));
    let view = f.w.show();
    assert!(view["comments"].as_array().unwrap().iter().any(|c| c["id"].as_str().is_some_and(|id| id.starts_with("reviewer-unread-after-post-fail-"))), "the endpoint holds a failure notice for the unconfirmed run");
    let row = view["reviewers"].as_array().unwrap().iter().find(|r| r["id"] == "reviewer-unread-after-post").unwrap();
    assert_eq!(row["status"], "failed", "the commander must not see success without a receipt");
    assert_eq!(row["verified"], false);
    assert!(row["reason"].as_str().unwrap().contains("확인하지 못함"));
    unreadable.store(false, std::sync::atomic::Ordering::SeqCst);
    let healed = reviewer_at(&f, &peer, &front, &args);
    assert!(healed.status.success(), "{}", String::from_utf8_lossy(&healed.stderr));
    assert_eq!(success_json(&healed)["verified"], true);
    let view = f.w.show();
    let restored = view["reviewers"].as_array().unwrap().iter().find(|r| r["id"] == "reviewer-unread-after-post").unwrap();
    assert_eq!(restored["status"], "succeeded");
    assert_eq!(std::fs::read_to_string(f.root.join("run-count")).unwrap().lines().count(), 1);
}
