use super::{Workspace, success};
use serde_json::json;
use std::{fs, process::Command};

// How the client classifies a stopped controller and responses over their limits.
// The snapshot alone may pass 16 MiB; a larger one is a certain error, and other routes keep 16 MiB.
pub(super) fn check(w: &Workspace, thread: &str) {
    use std::io::{BufRead, BufReader, Read, Write};
    let output = w
        .command(
            "stopped",
            "worker-a",
            json!({"operation":"comment","thread":thread,"body":"No fallback writer"}),
        )
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("service unavailable"));
    const MIB: usize = 1 << 20;
    let sizes = [
        64 * MIB,
        64 * MIB + 1,
        16 * MIB + 1,
        16 * MIB + 1,
        16 * MIB + 1,
    ];
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}/agent-company", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let mut heads = Vec::new();
        for (index, size) in sizes.into_iter().enumerate() {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let (mut head, mut length) = (String::new(), 0);
            loop {
                let mut line = String::new();
                let read = reader.read_line(&mut line).unwrap();
                assert_ne!(read, 0, "request ended early");
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
                if line == "\r\n" {
                    break;
                }
                head.push_str(&line);
            }
            reader.read_exact(&mut vec![0; length]).unwrap();
            // Stream the padding so the fixture holds no copy of the answer.
            let mut stream = reader.into_inner();
            let pad = (size - 10) as u64;
            let gzip = head.to_ascii_lowercase().contains("accept-encoding: gzip");
            assert_eq!(gzip, index < 3, "snapshot negotiation at request {index}");
            let body = |out: &mut dyn Write| -> std::io::Result<()> {
                out.write_all(b"{\"pad\":\"")?;
                std::io::copy(&mut std::io::repeat(b'a').take(pad), out)?;
                out.write_all(b"\"}")
            };
            if index < 2 {
                // The limit applies after decoding, including the byte beyond the bound.
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\ncontent-encoding: gzip\r\nconnection: close\r\n\r\n"
                )
                .unwrap();
                let mut encoder =
                    flate2::write::GzEncoder::new(stream, flate2::Compression::fast());
                body(&mut encoder).unwrap();
                encoder.finish().unwrap();
            } else {
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\ncontent-length: {size}\r\nconnection: close\r\n\r\n"
                )
                .unwrap();
                let _ = body(&mut stream);
            }
            heads.push(head.lines().next().unwrap().to_owned());
        }
        heads
    });
    let run = |args: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
        command
            .args(["workspace", args[0], &endpoint])
            .arg(w.credential("commander"));
        command.args(&args[1..]).output().unwrap()
    };
    let refused = |output: std::process::Output, expected: &str| {
        let error = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(!output.status.success());
        assert!(error.contains(expected), "{error}");
        error
    };
    assert_eq!(
        success(run(&["show"]))["pad"].as_str().unwrap().len(),
        64 * MIB - 10
    );
    let error = refused(run(&["show"]), "exceeds the 64 MiB limit for this read");
    assert!(!error.contains("outcome unknown"), "{error}");
    let inbox = success(run(&["inbox", "worker-a", "0"]));
    assert_eq!(inbox["pad"].as_str().unwrap().len(), 16 * MIB - 9);
    refused(
        run(&["source-observation", "oversized"]),
        "exceeds the 16 MiB limit for this read",
    );
    let request = w.directory.path().join("oversized-receipt.json");
    fs::write(&request, json!({"key":"oversized-receipt","command":{"operation":"comment","thread":"any","body":"Receipt too large"}}).to_string()).unwrap();
    let request = request.to_str().unwrap();
    refused(
        run(&["apply", request]),
        "exceeds the 16 MiB limit; outcome unknown",
    );
    assert_eq!(
        server.join().unwrap(),
        [
            "GET /agent-company/api/state HTTP/1.1",
            "GET /agent-company/api/state HTTP/1.1",
            "GET /agent-company/api/state?session=worker-a HTTP/1.1",
            "GET /agent-company/api/source-observations/oversized HTTP/1.1",
            "POST /agent-company/api/commands HTTP/1.1",
        ]
    );
}

#[test]
fn a_task_read_retries_a_bad_body_and_reports_the_recovered_failure() {
    use std::io::{BufRead, BufReader, Write};

    let w = Workspace::new();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}/agent-company", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        for body in ["{", r#"{"schema":"ac.workspace.v3","task":"some-task"}"#] {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
            }
            let mut stream = reader.into_inner();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "task", &endpoint])
        .arg(w.credential("commander"))
        .arg("some-task")
        .output()
        .unwrap();
    server.join().unwrap();
    let recovered = success(output);
    assert_eq!(recovered["schema"], "ac.workspace.v3");
    assert_eq!(recovered["read"]["attempts"], 2);
    assert_eq!(recovered["read"]["failures"].as_array().unwrap().len(), 1);
}
