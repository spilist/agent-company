use super::{CaptureFailure, scan_listening, wait_listening};

#[test]
fn readiness_discards_overlong_and_high_rate_prior_output() {
    let mut input = vec![b'x'; 1_048_576];
    input.push(b'\n');
    input.extend("noise\n".repeat(100_000).bytes());
    input.extend(b"Workspace listening on 127.0.0.1:1\n");
    input.extend(vec![b'z'; 1_048_576]);
    let mut ready = false;
    assert!(scan_listening(std::io::Cursor::new(input), |value| ready = value));
    assert!(ready);
}

#[test]
fn closed_output_alone_does_not_confirm_server_exit() {
    use std::process::{Command, Stdio};
    let mut child = Command::new(crate::process_support::fixture_binary())
        .arg("close-wait")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let result = wait_listening(&mut child);
    let alive = child.try_wait().unwrap().is_none();
    drop(child.stdin.take());
    child.wait().unwrap();
    assert!(alive && matches!(result, Err(CaptureFailure::ServerUnavailable(_))));
}
