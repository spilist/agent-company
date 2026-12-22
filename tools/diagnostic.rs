use std::{
    io::{Read, Write},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

#[derive(Default)]
pub(crate) struct Capture {
    line: Vec<u8>,
    selected: String,
    last: String,
}

impl Capture {
    fn feed(&mut self, bytes: &[u8]) {
        for byte in bytes {
            if *byte == b'\n' {
                self.end_line();
            } else if self.line.len() < 2048 {
                self.line.push(*byte);
            }
        }
    }

    fn end_line(&mut self) {
        let text = String::from_utf8_lossy(&self.line).trim().to_owned();
        self.line.clear();
        if text.is_empty() {
            return;
        }
        let lower = text.to_ascii_lowercase();
        if self.selected.is_empty()
            && ["error", "err!", "failed", "fatal", "enoent"]
                .iter()
                .any(|word| lower.contains(word))
        {
            self.selected.clone_from(&text);
        }
        self.last = text;
    }

    fn result(&mut self) -> (String, bool) {
        self.end_line();
        if self.selected.is_empty() {
            (self.last.clone(), false)
        } else {
            (self.selected.clone(), true)
        }
    }
}

fn collect_diagnostic(mut stream: impl Read, mut output: impl Write, capture: &Mutex<Capture>) {
    let mut buffer = [0u8; 4096];
    while let Ok(n) = stream.read(&mut buffer) {
        if n == 0 {
            break;
        }
        let _ = output.write_all(&buffer[..n]);
        if let Ok(mut capture) = capture.lock() {
            capture.feed(&buffer[..n]);
        }
    }
}

pub(crate) struct Collector {
    capture: Arc<Mutex<Capture>>,
    done: mpsc::Receiver<()>,
}

impl Collector {
    pub(crate) fn start(
        stream: impl Read + Send + 'static,
        output: impl Write + Send + 'static,
    ) -> Self {
        let capture = Arc::new(Mutex::new(Capture::default()));
        let (finished, done) = mpsc::channel();
        let shared = Arc::clone(&capture);
        std::thread::spawn(move || {
            collect_diagnostic(stream, output, &shared);
            let _ = finished.send(());
        });
        Self { capture, done }
    }

    pub(crate) fn finish_by(self, deadline: Instant) -> (String, bool) {
        let _ = self
            .done
            .recv_timeout(deadline.saturating_duration_since(Instant::now()));
        self.capture
            .lock()
            .map(|mut capture| capture.result())
            .unwrap_or_default()
    }
}

pub(crate) const DRAIN: Duration = Duration::from_secs(2);

#[cfg(test)]
mod diagnostic_tests {
    use super::*;
    use std::io::{self, Cursor};

    #[test]
    fn error_survives_warnings_and_later_parallel_output() {
        let stderr = format!(
            "{}npm ERR! network ECONNRESET\n",
            "warning-warning-warning\n".repeat(100)
        );
        let stdout = "ok1\nok2\nok3\nok4\n";
        let read = |text: String| {
            Collector::start(Cursor::new(text), io::sink()).finish_by(Instant::now() + DRAIN)
        };
        assert_eq!(read(stderr), ("npm ERR! network ECONNRESET".into(), true));
        assert!(!read(stdout.into()).1);
    }
}
