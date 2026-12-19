use super::Result;
use super::promise_detection::{Assessment, Classification, Judge};
use serde_json::json;

pub(super) struct DecisionsJudge;

const NAME: &str = "unrecorded_promise";
const INSTRUCTIONS: &str = "Return the probability that the speaker commits to a future action or outcome that should be tracked as a promise. Explicit future commitments such as 하겠다, 바꾸겠다, 열겠다, or a deferred promise after stated prerequisites are promises even when brief. Status reports, current work, clarifications, refusals and work already completed are not promises.";

fn fitted(text: &str) -> String {
    if serde_json::to_vec(text)
        .is_ok_and(|encoded| encoded.len() <= crate::decisions::INPUT_LIMIT - 2048)
    {
        return text.to_owned();
    }
    let mut budget = 12000usize.min(text.len());
    loop {
        let mut head = budget;
        while head > 0 && !text.is_char_boundary(head) {
            head -= 1;
        }
        let mut tail = text.len().saturating_sub(budget);
        while tail < text.len() && !text.is_char_boundary(tail) {
            tail += 1;
        }
        let candidate = format!("{}\n...\n{}", &text[..head], &text[tail..]);
        if serde_json::to_vec(&candidate)
            .is_ok_and(|encoded| encoded.len() <= crate::decisions::INPUT_LIMIT - 2048)
            || budget == 0
        {
            return candidate;
        }
        budget /= 2;
    }
}

impl Judge for DecisionsJudge {
    fn assess(&self, text: &str) -> Result<Assessment> {
        let text = fitted(text);
        let probability = crate::decisions::predicate(&json!(text), NAME, INSTRUCTIONS)?;
        if !probability.is_finite() || !(0.0..=1.0).contains(&probability) {
            return Err("Promise screening probability must be between zero and one".into());
        }
        let classification = if probability >= 0.5 {
            Classification::Promise
        } else {
            Classification::NotPromise
        };
        Ok(Assessment {
            classification,
            probability,
        })
    }
}

pub(super) fn configured() -> Option<&'static dyn Judge> {
    static JUDGE: DecisionsJudge = DecisionsJudge;
    Some(&JUDGE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::vault;
    use serde_json::Value;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        process::Command,
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, Ordering},
        },
        thread,
        time::Duration,
    };

    const KEY: &str = "fixture-promises-key-never-print";

    struct Mock {
        url: String,
        seen: Arc<Mutex<Vec<(String, Value)>>>,
        stop: Arc<AtomicBool>,
        handle: Option<thread::JoinHandle<()>>,
    }

    impl Mock {
        fn start(responses: Vec<(u16, String)>) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let url = format!("http://{}/v1/decisions", listener.local_addr().unwrap());
            let replies = Arc::new(Mutex::new(responses));
            let seen = Arc::new(Mutex::new(Vec::new()));
            let stop = Arc::new(AtomicBool::new(false));
            let (r, s, t) = (replies.clone(), seen.clone(), stop.clone());
            let handle = thread::spawn(move || {
                while !t.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            stream.set_nonblocking(false).unwrap();
                            let mut buffer = Vec::new();
                            let mut chunk = [0u8; 4096];
                            let header_end = loop {
                                match stream.read(&mut chunk) {
                                    Ok(0) => break None,
                                    Ok(n) => {
                                        buffer.extend_from_slice(&chunk[..n]);
                                        if let Some(pos) =
                                            buffer.windows(4).position(|w| w == b"\r\n\r\n")
                                        {
                                            let end = pos + 4;
                                            let headers = String::from_utf8_lossy(&buffer[..end]);
                                            let length = headers
                                                .lines()
                                                .find_map(|line| {
                                                    line.to_ascii_lowercase()
                                                        .strip_prefix("content-length:")
                                                        .and_then(|v| {
                                                            v.trim().parse::<usize>().ok()
                                                        })
                                                })
                                                .unwrap_or(0);
                                            while buffer.len() < end + length {
                                                match stream.read(&mut chunk) {
                                                    Ok(0) => break,
                                                    Ok(n) => buffer.extend_from_slice(&chunk[..n]),
                                                    Err(_) => break,
                                                }
                                            }
                                            break Some(end);
                                        }
                                    }
                                    Err(error)
                                        if error.kind() == std::io::ErrorKind::WouldBlock =>
                                    {
                                        thread::sleep(Duration::from_millis(5));
                                    }
                                    Err(_) => break None,
                                }
                            };
                            let Some(end) = header_end else {
                                continue;
                            };
                            let text = String::from_utf8_lossy(&buffer[..end]).into_owned();
                            let authorization = text
                                .lines()
                                .find_map(|line| {
                                    line.to_ascii_lowercase()
                                        .strip_prefix("authorization:")
                                        .map(|v| v.trim().to_owned())
                                })
                                .unwrap_or_default();
                            let body: Value =
                                serde_json::from_slice(&buffer[end..]).unwrap_or(Value::Null);
                            s.lock().unwrap().push((authorization, body));
                            let (status, reply) = {
                                let mut replies = r.lock().unwrap();
                                if replies.is_empty() {
                                    (500, "{}".into())
                                } else {
                                    replies.remove(0)
                                }
                            };
                            let reason = if status == 200 { "OK" } else { "Error" };
                            let response = format!(
                                "HTTP/1.1 {status} {reason}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
                                reply.len()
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
                seen,
                stop,
                handle: Some(handle),
            }
        }

        fn seen(&self) -> Vec<(String, Value)> {
            self.seen.lock().unwrap().clone()
        }
    }

    impl Drop for Mock {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    fn with_vault() -> (tempfile::TempDir, std::path::PathBuf) {
        let home = tempfile::tempdir().unwrap();
        vault::import_for_test(
            home.path(),
            crate::decisions::SLUG,
            crate::decisions::DESTINATION,
            format!("{}={KEY}\n", crate::decisions::KEY_NAME).as_bytes(),
        )
        .unwrap();
        let path = home.path().to_path_buf();
        (home, path)
    }

    fn ok_body(probability: f64) -> String {
        json!({
            "answers":[{"type":"predicate","name":NAME,"probability":probability}],
            "usage":{"input_tokens":20,"output_tokens":0,"total_tokens":20}
        })
        .to_string()
    }

    fn spawn_child(
        home: &std::path::Path,
        url: &str,
        probe: &str,
        root: &std::path::Path,
    ) -> std::process::Output {
        Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "workspace::promise_judge::tests::child_probe",
                "--nocapture",
            ])
            .env_clear()
            .env("HOME", home)
            .env("AC_DECISIONS_TEST_ENDPOINT", url)
            .env("PROMISES_CHILD", probe)
            .env("PROMISES_ROOT", root)
            .output()
            .unwrap()
    }

    fn assert_no_key(text: &str) {
        assert!(!text.contains(KEY), "secret leaked in test output");
    }

    #[test]
    fn oversized_text_is_bounded_before_the_shared_adapter() {
        let text = format!("{}가{}", "a".repeat(40000), "나".repeat(40000));
        let fitted = super::fitted(&text);
        assert!(fitted.len() < 30000);
        assert!(fitted.contains("..."));
        assert!(fitted.starts_with("aaa"));
        assert!(fitted.ends_with("나나나"));
        assert!(serde_json::to_vec(&fitted).unwrap().len() <= crate::decisions::INPUT_LIMIT - 2048);
    }

    #[test]
    fn decisions_judge_uses_the_shared_adapter_and_maps_the_predicate_probability() {
        let (_vault, home) = with_vault();
        let mock = Mock::start(vec![(200, ok_body(0.91))]);
        let root = tempfile::tempdir().unwrap();
        let output = spawn_child(&home, &mock.url, "assess", root.path());
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(output.status.success(), "{stdout}\n{stderr}");
        assert_no_key(&stdout);
        assert_no_key(&stderr);
        let seen = mock.seen();
        assert_eq!(seen.len(), 1);
        assert!(seen[0].0.eq_ignore_ascii_case(&format!("Bearer {KEY}")));
        assert_eq!(seen[0].1["model"], crate::decisions::MODEL);
        assert_eq!(seen[0].1["input"], "I will fix the board.");
        assert_eq!(seen[0].1["questions"][0]["type"], "predicate");
        assert_eq!(seen[0].1["questions"][0]["name"], NAME);
        assert_no_key(&format!("{:?}", seen[0].1));
    }

    #[test]
    fn corpus_score_runs_through_the_shared_adapter_at_threshold_0_8() {
        let (_vault, home) = with_vault();
        let mock = Mock::start(vec![
            (200, ok_body(0.97)),
            (200, ok_body(0.98)),
            (200, ok_body(0.95)),
            (200, ok_body(0.0)),
            (200, ok_body(0.0)),
            (200, ok_body(0.0)),
            (200, ok_body(0.0)),
        ]);
        let root = tempfile::tempdir().unwrap();
        let output = spawn_child(&home, &mock.url, "corpus", root.path());
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(output.status.success(), "{stdout}\n{stderr}");
        assert_no_key(&stdout);
        assert_no_key(&stderr);
        let report: Value = stdout
            .lines()
            .find_map(|line| line.strip_prefix("REPORT "))
            .map(|line| serde_json::from_str(line).unwrap())
            .unwrap();
        assert_eq!(report["cases"], 8);
        assert_eq!(report["suppressed"], 1);
        assert_eq!(report["judged"], 7);
        let score = &report["scores"][0];
        assert_eq!(score["threshold"], 0.8);
        assert_eq!(score["true_promises"], 3);
        assert_eq!(score["false_positives"], 0);
        assert_eq!(score["true_negatives"], 4);
        assert_eq!(score["missed_promises"], 0);
        assert_eq!(score["precision"], 1.0);
        assert_eq!(score["recall"], 1.0);
        let seen = mock.seen();
        assert_eq!(seen.len(), 7);
        assert_eq!(seen[0].1["model"], crate::decisions::MODEL);
        assert_eq!(seen[0].1["input"], "바꾸겠습니다.");
    }

    #[test]
    fn server_tick_screens_through_the_shared_adapter_and_retries_after_a_judge_error() {
        let (_vault, home) = with_vault();
        let first = tempfile::tempdir().unwrap();
        super::super::promise_screening_tests::register(first.path(), "worker-a");
        let thread = super::super::promise_screening_tests::main_thread(
            first.path(),
            "req",
            "Please fix the board.",
        );
        super::super::promise_screening_tests::comment(
            first.path(),
            "says-a",
            "worker-a",
            &thread,
            "I will fix the board.",
        );
        let mock = Mock::start(vec![(200, ok_body(0.93))]);
        let output = spawn_child(&home, &mock.url, "tick", first.path());
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(output.status.success(), "{stdout}\n{stderr}");
        assert_no_key(&stdout);
        assert_no_key(&stderr);
        assert_eq!(mock.seen().len(), 1);
        let view = super::super::promise_screening_tests::shown(first.path());
        let findings = view["promise_findings"].as_array().unwrap();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0]["status"], "open");
        assert_eq!(findings[0]["utterance_text"], "I will fix the board.");

        let second = tempfile::tempdir().unwrap();
        super::super::promise_screening_tests::register(second.path(), "worker-a");
        let thread = super::super::promise_screening_tests::main_thread(
            second.path(),
            "req2",
            "Please fix the terminal.",
        );
        super::super::promise_screening_tests::comment(
            second.path(),
            "says-b",
            "worker-a",
            &thread,
            "I will fix the terminal.",
        );
        let mock = Mock::start(vec![(500, "{}".into()), (200, ok_body(0.88))]);
        let output = spawn_child(&home, &mock.url, "tick-retry", second.path());
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(output.status.success(), "{stdout}\n{stderr}");
        assert_no_key(&stdout);
        assert_no_key(&stderr);
        assert!(
            stdout.contains("Decisions API returned HTTP 500"),
            "{stdout}"
        );
        assert_eq!(mock.seen().len(), 2);
        let view = super::super::promise_screening_tests::shown(second.path());
        assert_eq!(view["promise_findings"][0]["status"], "open");
    }

    #[test]
    #[ignore]
    fn child_probe() {
        let Ok(probe) = std::env::var("PROMISES_CHILD") else {
            return;
        };
        let root = std::path::PathBuf::from(std::env::var("PROMISES_ROOT").unwrap());
        match probe.as_str() {
            "assess" => {
                let assessment = DecisionsJudge.assess("I will fix the board.").unwrap();
                assert_eq!(assessment.classification, Classification::Promise);
                assert_eq!(assessment.probability, 0.91);
            }
            "tick" => {
                assert!(
                    super::super::promise_screening::tick(&root)
                        .unwrap()
                        .is_some()
                );
            }
            "tick-retry" => {
                let error = super::super::promise_screening::tick(&root).unwrap_err();
                println!("{error}");
                assert!(error.to_string().contains("HTTP 500"));
                assert!(
                    super::super::promise_screening::tick(&root)
                        .unwrap()
                        .is_some()
                );
            }
            "corpus" => {
                let report = super::super::promise_evaluation::score(
                    &DecisionsJudge,
                    &[super::super::promise_screening::THRESHOLD],
                )
                .unwrap();
                println!("REPORT {}", serde_json::to_string(&report).unwrap());
            }
            _ => panic!("unknown probe"),
        }
    }
}
