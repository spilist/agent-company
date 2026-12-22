use super::*;
use std::{
    fs,
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    os::unix::fs::PermissionsExt,
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};

pub(super) fn address_of(url: &str) -> SocketAddr {
    url.trim_start_matches("http://")
        .trim_end_matches("/mcp")
        .parse()
        .unwrap()
}

pub(super) fn check(
    target: &str,
    token: &Path,
    thread: &str,
    mode: Option<&str>,
) -> (bool, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command
        .args(["workspace", "mcp-check", target])
        .arg(token)
        .arg(thread);
    if let Some(mode) = mode {
        command.arg(mode);
    }
    let output = command.output().unwrap();
    (
        output.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
    )
}

pub(super) fn check_session(
    target: &str,
    token: &Path,
    thread: &str,
    mode: &str,
    session: &str,
) -> (bool, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command
        .args(["workspace", "mcp-check", target])
        .arg(token)
        .arg(thread)
        .arg(mode)
        .arg(session);
    let output = command.output().unwrap();
    (
        output.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
    )
}

pub(super) fn comment_count(w: &Workspace) -> usize {
    w.show()["comments"].as_array().unwrap().len()
}

pub(super) fn copy_token(path: &Path, token: &str) {
    fs::write(path, token).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
}

pub(super) fn raw_post(url: &str, token: &str, body: &str) {
    let mut stream = TcpStream::connect(address_of(url)).unwrap();
    let request = format!(
        "POST /mcp HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).unwrap();
}

pub(super) fn read_head(stream: &mut TcpStream) -> std::io::Result<(Vec<u8>, usize)> {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        match stream.read(&mut byte) {
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
            Ok(0) => break,
            Ok(_) => head.push(byte[0]),
        }
    }
    let text = String::from_utf8_lossy(&head).to_ascii_lowercase();
    let length = text
        .lines()
        .find_map(|line| line.strip_prefix("content-length:"))
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(0);
    Ok((head, length))
}

pub(super) fn force_close(head: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for line in head.split(|byte| *byte == b'\n') {
        let lower = String::from_utf8_lossy(line).to_ascii_lowercase();
        if line == b"\r" || line.is_empty() || lower.starts_with("connection:") {
            continue;
        }
        out.extend_from_slice(line);
        out.push(b'\n');
    }
    out.extend_from_slice(b"Connection: close\r\n\r\n");
    out
}

pub(super) fn proxy(mut client: TcpStream, backend: Option<SocketAddr>) {
    let _ = client.set_read_timeout(Some(Duration::from_secs(15)));
    let refuse = |client: &mut TcpStream| {
        let _ = client.write_all(
            b"HTTP/1.1 502 Bad Gateway\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
        );
    };
    let Some(backend) = backend else {
        refuse(&mut client);
        return;
    };
    let Ok((head, length)) = read_head(&mut client) else {
        return;
    };
    let mut body = vec![0; length];
    if length > 0 && client.read_exact(&mut body).is_err() {
        return;
    }
    let Ok(mut server) = TcpStream::connect_timeout(&backend, Duration::from_secs(2)) else {
        refuse(&mut client);
        return;
    };
    let _ = server.set_read_timeout(Some(Duration::from_secs(15)));
    if server.write_all(&force_close(&head)).is_err()
        || (length > 0 && server.write_all(&body).is_err())
    {
        refuse(&mut client);
        return;
    }
    let Ok((rhead, rlength)) = read_head(&mut server) else {
        refuse(&mut client);
        return;
    };
    let mut rbody = vec![0; rlength];
    if rlength > 0 && server.read_exact(&mut rbody).is_err() {
        return;
    }
    let _ = client.write_all(&force_close(&rhead));
    if rlength > 0 {
        let _ = client.write_all(&rbody);
    }
}

pub(super) struct Router {
    address: SocketAddr,
    target: Arc<Mutex<Option<SocketAddr>>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Router {
    pub(super) fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let target = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let (shared, stopped) = (target.clone(), stop.clone());
        let handle = std::thread::spawn(move || {
            while !stopped.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((client, _)) => {
                        let backend = *shared.lock().unwrap();
                        std::thread::spawn(move || proxy(client, backend));
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            address,
            target,
            stop,
            handle: Some(handle),
        }
    }

    pub(super) fn url(&self) -> String {
        format!("http://{}/mcp", self.address)
    }

    pub(super) fn set(&self, backend: Option<SocketAddr>) {
        *self.target.lock().unwrap() = backend;
    }
}

impl Drop for Router {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}
