use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    io::{Read, Write},
    net::TcpListener,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

#[derive(Clone)]
pub struct Seen {
    pub body: Value,
    pub authorization: String,
}

pub struct MockDecisions {
    pub url: String,
    requests: Arc<Mutex<Vec<Seen>>>,
    probabilities: Arc<Mutex<VecDeque<f64>>>,
    conditional: Arc<Mutex<VecDeque<(String, f64, f64)>>>,
    failures: Arc<Mutex<usize>>,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl MockDecisions {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/v1/decisions", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let probabilities = Arc::new(Mutex::new(VecDeque::new()));
        let conditional = Arc::new(Mutex::new(VecDeque::new()));
        let failures = Arc::new(Mutex::new(0usize));
        let stop = Arc::new(AtomicBool::new(false));
        let (r, p, c, s, f) = (
            requests.clone(),
            probabilities.clone(),
            conditional.clone(),
            stop.clone(),
            failures.clone(),
        );
        let handle = thread::spawn(move || {
            while !s.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        stream.set_nonblocking(false).ok();
                        stream.set_read_timeout(Some(Duration::from_secs(2))).ok();
                        let Some(seen) = read_request(&mut stream) else {
                            continue;
                        };
                        let probability = {
                            let mut rules = c.lock().unwrap();
                            if rules.is_empty() {
                                p.lock().unwrap().pop_front().unwrap_or(0.0)
                            } else {
                                let (needle, present, absent) = rules.pop_front().unwrap();
                                let input = seen.body["input"].as_str().unwrap_or("");
                                if input.contains(&needle) {
                                    present
                                } else {
                                    absent
                                }
                            }
                        };
                        r.lock().unwrap().push(seen);
                        {
                            let mut left = f.lock().unwrap();
                            if *left > 0 {
                                *left -= 1;
                                let _ = stream.write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                                continue;
                            }
                        }
                        let body = json!({
                            "answers":[{"type":"predicate","name":"commander_action_unasked","probability":probability}],
                            "usage":{"input_tokens":100,"output_tokens":0,"total_tokens":100}
                        })
                        .to_string();
                        let response = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        let _ = stream.write_all(response.as_bytes());
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            url,
            requests,
            probabilities,
            conditional,
            failures,
            stop,
            handle: Some(handle),
        }
    }

    pub fn push(&self, probability: f64) {
        self.probabilities.lock().unwrap().push_back(probability);
    }

    pub fn push_for(&self, needle: &str, present: f64, absent: f64) {
        self.conditional
            .lock()
            .unwrap()
            .push_back((needle.to_owned(), present, absent));
    }

    pub fn fail_next(&self, count: usize) {
        *self.failures.lock().unwrap() = count;
    }

    pub fn requests(&self) -> Vec<Seen> {
        self.requests.lock().unwrap().clone()
    }
}

impl Drop for MockDecisions {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn read_request(stream: &mut std::net::TcpStream) -> Option<Seen> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 1024];
    let split = loop {
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 {
            return None;
        }
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(position) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            break position;
        }
    };
    let head = String::from_utf8_lossy(&buffer[..split]).to_lowercase();
    let length = head
        .lines()
        .find_map(|line| line.strip_prefix("content-length:"))
        .and_then(|value| value.trim().parse::<usize>().ok())?;
    let authorization = head
        .lines()
        .find_map(|line| line.strip_prefix("authorization:"))
        .unwrap_or("")
        .trim()
        .to_owned();
    let start = split + 4;
    while buffer.len() < start + length {
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 {
            return None;
        }
        buffer.extend_from_slice(&chunk[..read]);
    }
    let body = serde_json::from_slice(&buffer[start..start + length]).ok()?;
    Some(Seen {
        body,
        authorization,
    })
}
