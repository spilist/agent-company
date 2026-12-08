use super::{Workspace, success};
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    process::{Command, Stdio},
};

fn command(w: &Workspace, key: &str, actor: &str, operation: Value) -> Command {
    let path = w.directory.path().join(format!("{key}.delivery.json"));
    fs::write(&path, json!({"key":key,"command":operation}).to_string()).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ac"));
    cmd.args(["workspace", "delivery", "apply"])
        .arg(&w.endpoint)
        .arg(w.credential(actor))
        .arg(path);
    cmd
}
fn apply(w: &Workspace, key: &str, actor: &str, operation: Value) -> Value {
    success(command(w, key, actor, operation).output().unwrap())["result"].clone()
}
fn poll() -> Value {
    json!({"operation":"poll","provider_session":"fixture-worker-a","availability":"idle","detail":"Matching loaded native fixture"})
}
fn reject(w: &Workspace, key: &str, actor: &str, operation: Value) {
    let out = command(w, key, actor, operation).output().unwrap();
    assert_eq!(
        out.status.code(),
        Some(2),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
}
fn received(record: &Value) -> Value {
    json!({"operation":"received","delivery":record["id"],"digest":record["digest"]})
}
fn read(w: &Workspace, id: &str) -> Value {
    read_as(w, "worker-a", id)
}
fn read_as(w: &Workspace, actor: &str, id: &str) -> Value {
    success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "delivery", "read"])
            .arg(&w.endpoint)
            .arg(w.credential(actor))
            .arg(id)
            .output()
            .unwrap(),
    )
}

#[test]
fn delivery_claim_is_one_shot_and_receipt_covers_only_the_read_batch() {
    let w = Workspace::new();
    w.open();
    let a = command(&w, "claim-a", "worker-a", poll())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let b = command(&w, "claim-b", "worker-a", poll())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let results = [
        success(a.wait_with_output().unwrap()),
        success(b.wait_with_output().unwrap()),
    ];
    assert_eq!(
        results
            .iter()
            .filter(|r| r["result"]["send"] == true)
            .count(),
        1
    );
    let winner = results
        .iter()
        .find(|r| r["result"]["send"] == true)
        .unwrap();
    let delivery = &winner["result"]["delivery"];
    let id = delivery["id"].as_str().unwrap();
    assert_eq!(apply(&w, id, "worker-a", poll())["send"], false);
    let batch = read(&w, id);
    assert_eq!(batch["delivery"]["digest"], delivery["digest"]);
    assert_eq!(
        w.show()["comments"][0]["acknowledged_by"],
        json!([]),
        "fetch must not acknowledge on the model's behalf"
    );
    reject(&w, "other-reader", "worker-b", received(delivery));
    reject(
        &w,
        "wrong-digest",
        "worker-a",
        json!({"operation":"received","delivery":id,"digest":"wrong"}),
    );
    w.apply("later-comment","commander",json!({"operation":"comment","thread":"ws-request-task","body":"A condition appended during delivery"}));
    let receipt = apply(&w, "receiver-read", "worker-a", received(delivery));
    assert_eq!(receipt["delivery"]["phase"], "received");
    assert_eq!(
        apply(&w, "receiver-read", "worker-a", received(delivery)),
        receipt
    );
    let view = w.show();
    assert_eq!(view["comments"][0]["acknowledged_by"], json!(["worker-a"]));
    assert_eq!(view["comments"][1]["acknowledged_by"], json!([]));
    let late = apply(
        &w,
        "late-native-result",
        "worker-a",
        json!({"operation":"record","delivery":id,"outcome":{"kind":"accepted","submission":"native-1"}}),
    );
    assert_eq!(late["delivery"]["phase"], "received");
    assert_eq!(late["delivery"]["native_id"], "native-1");
    let next = apply(&w, "next-batch", "worker-a", poll());
    assert_eq!(next["delivery"]["messages"].as_array().unwrap().len(), 1);
    assert_eq!(next["delivery"]["messages"][0]["id"], "later-comment");
    reject(
        &w,
        id,
        "worker-a",
        json!({"operation":"poll","provider_session":"changed","availability":"idle","detail":"Different input under an old key"}),
    );
}

#[test]
fn delivery_routing_and_provider_identity_are_checked_at_receipt_and_claim() {
    let w = Workspace::new();
    w.open();
    reject(
        &w,
        "wrong-provider",
        "worker-a",
        json!({"operation":"poll","provider_session":"fixture-worker-b","availability":"idle","detail":"Wrong session"}),
    );
    assert_eq!(
        apply(
            &w,
            "claude-engine",
            "worker-b",
            json!({"operation":"poll","provider_session":"fixture-worker-b","availability":"idle","detail":"Claude Code session without routed input"}),
        )["send"],
        false
    );
    reject(&w, "commander-connector", "commander", poll());
    let old = apply(&w, "old-route", "worker-a", poll())["delivery"].clone();
    w.apply("same-session-new-generation","commander",json!({"operation":"assign","thread":"ws-request-task","generation":w.show()["threads"][0]["generation"],"expected":w.basis(),"session":"worker-a","reason":"New routing epoch even for the same provider identity"}));
    assert_eq!(read(&w, "old-route")["delivery"]["current"], false);
    assert_eq!(
        apply(&w, "stale-read", "worker-a", received(&old))["delivery"]["phase"],
        "stale"
    );
    assert_eq!(w.show()["comments"][0]["acknowledged_by"], json!([]));
    let new = apply(&w, "new-route", "worker-a", poll());
    assert_eq!(new["send"], true);
    assert_ne!(new["delivery"]["generation"], old["generation"]);
}

#[test]
fn delivery_retry_requires_manage_authority_and_two_distinct_recovery_assertions() {
    let w = Workspace::new();
    w.open();
    apply(&w, "paused-claimant", "worker-a", poll());
    let no_submission = json!({"reference":"fixture:completed-claim","observation":"The old claim process exited and the native submission method was never invoked."});
    let quiescence = json!({"reference":"fixture:joined-claimant","observation":"The old caller has terminated and there is no in-flight provider operation."});
    let retry = json!({"operation":"retry","delivery":"paused-claimant","non_submission":no_submission,"quiescence":quiescence});
    reject(&w, "ungranted-retry", "worker-a", retry.clone());
    w.apply("manage-recovery","commander",json!({"operation":"grant","session":"worker-a","scope":{"kind":"target","key":"task:ws-request-task"},"capabilities":["manage"],"source":w.show()["comments"][0]["source"],"reason":"Authorize this fixture recovery"}));
    let mut incomplete = retry.clone();
    incomplete["quiescence"] = Value::Null;
    reject(&w, "old-caller-can-resume", "worker-a", incomplete);
    let mut incomplete = retry.clone();
    incomplete["non_submission"] = Value::Null;
    reject(&w, "closed-socket-alone", "worker-a", incomplete);
    assert_eq!(
        apply(&w, "no-second-permission", "worker-a", poll())["send"],
        false
    );
    assert_eq!(
        apply(&w, "explicit-recovery", "worker-a", retry)["delivery"]["phase"],
        "retryable"
    );
    let next = apply(&w, "replacement-claim", "worker-a", poll());
    assert_eq!(next["send"], true);
    assert_ne!(next["delivery"]["id"], "paused-claimant");
    let conflict = apply(
        &w,
        "contradictory-native-evidence",
        "worker-a",
        json!({"operation":"record","delivery":"paused-claimant","outcome":{"kind":"accepted","submission":"unexpected-old-effect"}}),
    );
    assert_eq!(conflict["delivery"]["phase"], "retryable");
    assert!(
        conflict["delivery"]["problem"]
            .as_str()
            .unwrap()
            .contains("Recovery conflict")
    );
    assert_eq!(
        w.show()["delivery"]["attempts"].as_array().unwrap().len(),
        2
    );
    apply(
        &w,
        "replacement-read",
        "worker-a",
        received(&next["delivery"]),
    );
    w.apply("input-after-conflict", "commander", json!({"operation":"comment","thread":"ws-request-task","body":"New input cannot bypass contradictory recovery evidence."}));
    assert_eq!(
        apply(&w, "conflict-blocks-next", "worker-a", poll())["send"],
        false
    );
    assert_eq!(
        w.show()["delivery"]["pending"][0]["blocked_by"],
        "paused-claimant"
    );
}

#[test]
fn separate_message_acknowledgement_allows_later_input_without_claiming_native_receipt() {
    let w = Workspace::new();
    w.open();
    apply(&w, "first-native-attempt", "worker-a", poll());
    w.apply(
        "explicit-message-read",
        "worker-a",
        json!({"operation":"acknowledge","thread":"ws-request-task","comment":"request"}),
    );
    let old = read(&w, "first-native-attempt");
    assert_eq!(old["delivery"]["phase"], "uncertain");
    assert_eq!(old["delivery"]["messages_received"], true);
    assert_eq!(old["receipt_command"], Value::Null);
    w.apply(
        "next-external-message",
        "commander",
        json!({"operation":"comment","thread":"ws-request-task","body":"A distinct later input."}),
    );
    let next = apply(&w, "second-native-attempt", "worker-a", poll());
    assert_eq!(next["send"], true);
    assert_eq!(next["delivery"]["messages"].as_array().unwrap().len(), 1);
    assert_eq!(
        next["delivery"]["messages"][0]["id"],
        "next-external-message"
    );
}

#[cfg(unix)]
mod native {
    use super::*;
    use std::{
        os::unix::net::UnixListener,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        thread,
    };
    use tungstenite::Message;

    #[derive(Clone, Copy)]
    enum Reply {
        Accept,
        Drop,
        Reject,
    }

    fn endpoint(
        w: &Workspace,
        statuses: Vec<Value>,
        reply: Reply,
    ) -> (String, Arc<AtomicUsize>, thread::JoinHandle<()>) {
        let path = w.directory.path().join("codex.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let count = Arc::new(AtomicUsize::new(0));
        let observed = count.clone();
        let handle = thread::spawn(move || {
            for status in statuses {
                let (stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(std::time::Duration::from_secs(10)))
                    .unwrap();
                let mut socket = tungstenite::accept(stream).unwrap();
                while let Ok(message) = socket.read() {
                    let Message::Text(text) = message else {
                        continue;
                    };
                    let request: Value = serde_json::from_str(&text).unwrap();
                    let result = match request["method"].as_str().unwrap() {
                        "initialize" => json!({"userAgent":"fixture"}),
                        "initialized" => continue,
                        "thread/read" => {
                            json!({"thread":{"id":"fixture-worker-a","status":status}})
                        }
                        "account/read" => json!({"requiresOpenaiAuth":false,"account":null}),
                        "turn/start" => {
                            let n = observed.fetch_add(1, Ordering::SeqCst) + 1;
                            assert_eq!(request["params"]["threadId"], "fixture-worker-a");
                            let delivery =
                                request["params"]["clientUserMessageId"].as_str().unwrap();
                            assert!(delivery.starts_with("delivery-"));
                            assert!(
                                request["params"]["input"][0]["text"]
                                    .as_str()
                                    .unwrap()
                                    .starts_with(&format!("Agent Company delivery {delivery}."))
                            );
                            match reply {
                                Reply::Drop => break,
                                Reply::Reject => {
                                    socket.send(Message::Text(json!({"id":request["id"],"error":{"code":-32600,"message":"The observed idle state changed before submission"}}).to_string().into())).unwrap();
                                    continue;
                                }
                                Reply::Accept => {}
                            }
                            json!({"turn":{"id":format!("native-{n}"),"status":"inProgress","items":[]}})
                        }
                        other => panic!("Unexpected native operation {other}"),
                    };
                    socket
                        .send(Message::Text(
                            json!({"id":request["id"],"result":result})
                                .to_string()
                                .into(),
                        ))
                        .unwrap();
                }
            }
        });
        (format!("unix://{}", path.display()), count, handle)
    }
    fn watch(w: &Workspace, endpoint: &str) -> Value {
        success(
            Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["workspace", "delivery", "watch"])
                .arg(&w.endpoint)
                .arg(w.credential("worker-a"))
                .arg(endpoint)
                .arg("--once")
                .output()
                .unwrap(),
        )
    }

    #[test]
    fn delivery_provider_acceptance_with_lost_response_does_not_repeat_after_restart() {
        let mut w = Workspace::new();
        w.open();
        let (endpoint, count, native) = endpoint(&w, vec![json!({"type":"idle"}); 2], Reply::Drop);
        let first = watch(&w, &endpoint);
        assert_eq!(first["result"]["delivery"]["phase"], "uncertain");
        assert_eq!(count.load(Ordering::SeqCst), 1);
        w.stop();
        w.start();
        assert_eq!(watch(&w, &endpoint)["result"]["send"], false);
        native.join().unwrap();
        assert_eq!(count.load(Ordering::SeqCst), 1);
        let delivery = &first["result"]["delivery"];
        let fetched = read(&w, delivery["id"].as_str().unwrap());
        assert_eq!(fetched["comments"][0]["selected"], true);
        assert_eq!(
            apply(
                &w,
                "observed-after-disconnect",
                "worker-a",
                received(delivery)
            )["delivery"]["phase"],
            "received"
        );
    }

    #[test]
    fn delivery_lost_claim_response_gives_no_repeated_send_permission() {
        let w = Workspace::new();
        w.open();
        let token = fs::read_to_string(w.credential("worker-a")).unwrap();
        let body = json!({"key":"lost-claim","command":poll()}).to_string();
        let mut stream = std::net::TcpStream::connect(
            w.endpoint
                .trim_start_matches("http://")
                .trim_end_matches("/agent-company"),
        )
        .unwrap();
        stream.write_all(format!("POST /agent-company/api/delivery HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",token.trim(),body.len()).as_bytes()).unwrap();
        let mut headers = vec![];
        let mut byte = [0u8];
        while !headers.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut byte).unwrap();
            headers.push(byte[0]);
        }
        assert!(String::from_utf8(headers).unwrap().contains("200 OK"));
        drop(stream);
        assert_eq!(w.show()["delivery"]["attempts"][0]["phase"], "uncertain");
        let (endpoint, count, native) = endpoint(&w, vec![json!({"type":"idle"})], Reply::Accept);
        assert_eq!(watch(&w, &endpoint)["result"]["send"], false);
        native.join().unwrap();
        assert_eq!(count.load(Ordering::SeqCst), 0);
        assert_eq!(apply(&w, "lost-claim", "worker-a", poll())["send"], false);
    }

    #[test]
    fn delivery_nonidle_input_is_unclaimed_and_starts_once_after_becoming_idle() {
        let w = Workspace::new();
        w.open();
        let (endpoint, count, native) = endpoint(
            &w,
            vec![
                json!({"type":"active","activeFlags":["waitingOnUserInput"]}),
                json!({"type":"active","activeFlags":[]}),
                json!({"type":"notLoaded"}),
                json!({"type":"idle"}),
                json!({"type":"idle"}),
            ],
            Reply::Accept,
        );
        for availability in ["question", "busy", "unavailable"] {
            assert_eq!(watch(&w, &endpoint)["result"]["send"], false);
            assert_eq!(count.load(Ordering::SeqCst), 0);
            let view = w.show();
            assert_eq!(view["delivery"]["attempts"], json!([]));
            assert_eq!(
                view["delivery"]["connectors"][0]["availability"],
                availability
            );
            assert_eq!(view["delivery"]["pending"][0]["count"], 1);
        }
        let submitted = watch(&w, &endpoint);
        assert_eq!(submitted["result"]["delivery"]["phase"], "submitted");
        assert_eq!(submitted["result"]["delivery"]["native_id"], "native-1");
        assert_eq!(watch(&w, &endpoint)["result"]["send"], false);
        native.join().unwrap();
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn delivery_rejection_after_idle_does_not_resubmit_the_uncertain_attempt() {
        let w = Workspace::new();
        w.open();
        let (endpoint, count, native) =
            endpoint(&w, vec![json!({"type":"idle"}); 2], Reply::Reject);
        let first = watch(&w, &endpoint);
        assert_eq!(first["result"]["delivery"]["phase"], "uncertain");
        assert_eq!(watch(&w, &endpoint)["result"]["send"], false);
        native.join().unwrap();
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }
}

#[test]
fn new_provider_registration_cannot_claim_codex_delivery() {
    let w = Workspace::new();
    w.apply("register-future", "commander", json!({"operation":"register","session":"future","engine":"future-cli2","provider_session":"future-native","label":"Future"}));
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg("future")
            .output()
            .unwrap()
            .status
            .success()
    );
    let before = w.show()["delivery"].clone();
    reject(
        &w,
        "future-poll",
        "future",
        json!({"operation":"poll","provider_session":"future-native","availability":"idle","detail":"unsupported fixture"}),
    );
    assert_eq!(w.show()["delivery"], before);
}

#[cfg(unix)]
#[test]
fn claude_wake_hook_claims_once_for_its_own_idle_session_and_leaves_receipt_to_the_reader() {
    use std::os::unix::fs::PermissionsExt;
    let w = Workspace::new();
    w.open();
    w.apply("to-claude","commander",json!({"operation":"assign","thread":"ws-request-task","generation":w.show()["threads"][0]["generation"],"expected":w.basis(),"session":"worker-b","reason":"Route the request to the Claude Code session"}));
    let claude = w.directory.path().join("claude");
    let list = |status: &str| {
        fs::write(&claude, format!("#!/bin/sh\necho '[{{\"sessionId\":\"other\",\"status\":\"busy\"}},{{\"sessionId\":\"fixture-worker-b\",\"status\":\"{status}\"}}]'\n")).unwrap();
        fs::set_permissions(&claude, fs::Permissions::from_mode(0o755)).unwrap();
    };
    list("idle");
    let credential = w.credential("worker-b");
    let credential = credential.to_str().unwrap();
    let hook = |args: &[&str], session: &str| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "delivery", "wake"])
            .args(args)
            .env("AC_CLAUDE", &claude)
            .env("XDG_STATE_HOME", w.directory.path().join("state"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let event = json!({"hook_event_name":"Stop","session_id":session}).to_string();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(event.as_bytes())
            .unwrap();
        child
    };
    let enrolled = [w.endpoint.as_str(), credential];
    let other = hook(&enrolled, "another-session")
        .wait_with_output()
        .unwrap();
    assert_eq!(
        other.status.code(),
        Some(0),
        "a hook in another session must stay silent"
    );
    assert!(other.stderr.is_empty());
    let woke = hook(&enrolled, "fixture-worker-b")
        .wait_with_output()
        .unwrap();
    assert_eq!(woke.status.code(), Some(2), "exit status 2 is the wake");
    let text = String::from_utf8(woke.stderr).unwrap();
    let id = text
        .strip_prefix("Agent Company delivery ")
        .and_then(|rest| rest.split('.').next())
        .unwrap();
    assert!(
        text.contains(&format!(
            "'delivery' 'read' '{}' '{credential}' '{id}'",
            w.endpoint
        )),
        "{text}"
    );
    let batch = read_as(&w, "worker-b", id);
    assert_eq!(batch["delivery"]["phase"], "uncertain");
    assert!(batch["receipt_command"].is_string());
    let receipt = apply(&w, "claude-read", "worker-b", received(&batch["delivery"]));
    assert_eq!(receipt["delivery"]["phase"], "received");
    for args in [
        vec!["http://127.0.0.1:9/agent-company", credential],
        vec![w.endpoint.as_str()],
        vec![w.endpoint.as_str(), credential, "--extra"],
        vec![w.endpoint.as_str(), "/nonexistent/credential"],
    ] {
        let failed = hook(&args, "fixture-worker-b").wait_with_output().unwrap();
        assert_eq!(
            failed.status.code(),
            Some(1),
            "{args:?} must never look like a wake"
        );
        assert!(failed.stderr.is_empty());
    }
    // A busy session leaves later input pending, and a newer waiter replaces the older one.
    w.apply("claude-later","commander",json!({"operation":"comment","thread":"ws-request-task","body":"Later input while the session is busy"}));
    list("busy");
    let older = hook(&enrolled, "fixture-worker-b");
    std::thread::sleep(std::time::Duration::from_millis(1500));
    let mut newer = hook(&enrolled, "fixture-worker-b");
    assert_eq!(older.wait_with_output().unwrap().status.code(), Some(0));
    assert!(
        newer.try_wait().unwrap().is_none(),
        "the newer waiter keeps waiting while busy"
    );
    newer.kill().unwrap();
    newer.wait().unwrap();
    let view = w.show();
    assert_eq!(view["delivery"]["attempts"].as_array().unwrap().len(), 1);
    assert_eq!(view["delivery"]["connectors"][0]["availability"], "busy");
}

#[cfg(unix)]
#[test]
fn pane_connector_types_one_line_through_ssh_only_at_an_empty_prompt() {
    use std::os::unix::fs::PermissionsExt;
    let w = Workspace::new();
    w.open();
    let bin = w.directory.path().join("bin");
    fs::create_dir_all(&bin).unwrap();
    let log = w.directory.path().join("tmux.log");
    let screen = w.directory.path().join("screen");
    // The stand-in remote shell runs the single command line it is given, as sshd would.
    let ssh = "#!/bin/sh\nfor last; do :; done\nexec sh -c \"$last\"\n";
    // The stand-in pane shows pasted text on its input line until Enter arrives.
    let tmux = format!(
        "#!/bin/sh\nprintf '%s|' \"$@\" >> '{log}'\necho >> '{log}'\ncase \" $* \" in\n *' capture-pane '*) echo '%7 4242 0 0 claude'; cat '{screen}' ;;\n *' display-message '*) echo '%7 claude' ;;\n *' load-buffer '*) cat > '{log}.pasted' ;;\n *' paste-buffer '*) echo '❯ pasted' > '{screen}' ;;\n *' send-keys '*) echo '❯ ' > '{screen}' ;;\nesac\n",
        log = log.display(),
        screen = screen.display()
    );
    for (name, body) in [("ssh", ssh), ("tmux", tmux.as_str())] {
        fs::write(bin.join(name), body).unwrap();
        fs::set_permissions(bin.join(name), fs::Permissions::from_mode(0o755)).unwrap();
    }
    let target = "ma'in session:0.1";
    let once = || {
        success(
            Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["workspace", "delivery", "pane"])
                .arg(&w.endpoint)
                .arg(w.credential("worker-a"))
                .args([target, "--ssh", "worker-host", "--once"])
                .env(
                    "PATH",
                    format!("{}:{}", bin.display(), std::env::var("PATH").unwrap()),
                )
                .output()
                .unwrap(),
        )
    };
    fs::write(&screen, "❯ a person is typing\n").unwrap();
    assert_eq!(once()["result"]["send"], false);
    assert_eq!(
        w.show()["delivery"]["connectors"][0]["availability"],
        "busy"
    );
    assert!(!fs::read_to_string(&log).unwrap().contains("paste-buffer"));
    fs::write(&screen, "earlier output\n❯ \n").unwrap();
    let recorded = once();
    assert_eq!(recorded["result"]["delivery"]["phase"], "submitted");
    assert_eq!(
        recorded["result"]["delivery"]["native_id"],
        "tmux %7 4242 then Idle"
    );
    let id = recorded["result"]["delivery"]["id"].as_str().unwrap();
    let pasted = fs::read_to_string(format!("{}.pasted", log.display())).unwrap();
    assert!(pasted.starts_with(&format!("Agent Company delivery {id}.")) && !pasted.contains('\n'));
    let calls = fs::read_to_string(&log).unwrap();
    assert!(
        calls.contains(&format!("paste-buffer|-p|-d|-b|ac-{id}|-t|%7|")),
        "{calls}"
    );
    assert!(calls.contains("send-keys|-t|%7|Enter|"));
    assert!(
        calls.contains(&format!("display-message|-p|-t|{target}|")),
        "the operator's target is resolved once: {calls}"
    );
    assert_eq!(calls.matches("paste-buffer").count(), 1);
    assert_eq!(
        once()["result"]["send"],
        false,
        "an unacknowledged batch is not typed again"
    );
    assert_eq!(
        fs::read_to_string(&log)
            .unwrap()
            .matches("paste-buffer")
            .count(),
        1
    );
}

#[test]
fn a_held_conversation_waits_for_automated_input_but_not_for_a_person() {
    let w = Workspace::new();
    w.open();
    let first = apply(&w, "first", "worker-a", poll())["delivery"].clone();
    apply(&w, "first-received", "worker-a", received(&first));
    w.apply("reg-source","commander",json!({"operation":"register","session":"unit-trigger","engine":"systemd","provider_session":"fixture:units","label":"Units"}));
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg("unit-trigger")
            .output()
            .unwrap()
            .status
            .success()
    );
    // A standing conversation for events, held for two seconds, and an urgent one beside it.
    let held = w.apply("events","commander",json!({"operation":"discuss","target":{"kind":"session","id":"worker-a"},"body":"Standing instruction for events","session":"worker-a"}))["result"]["thread"].as_str().unwrap().to_owned();
    let opened = apply(&w, "opened", "worker-a", poll())["delivery"].clone();
    apply(&w, "opened-received", "worker-a", received(&opened));
    let set = w.apply("hold","commander",json!({"operation":"hold","thread":held,"seconds":2,"reason":"Informational events may wait"}));
    assert_eq!(set["result"]["seconds"], 2);
    let generation = |w: &Workspace| {
        w.show()["threads"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == held.as_str())
            .unwrap()["generation"]
            .clone()
    };
    let before = generation(&w);
    for n in 0..3 {
        w.apply(
            &format!("event-{n}"),
            "unit-trigger",
            json!({"operation":"comment","thread":held,"body":format!("event {n}")}),
        );
    }
    let early = apply(&w, "early", "worker-a", poll());
    assert_eq!(
        early["send"], false,
        "held automated input is not claimed early"
    );
    let pending = w.show()["delivery"]["pending"][0].clone();
    assert_eq!(pending["count"], 3);
    assert!(pending["due_at"].is_string(), "{pending}");
    // Urgent input in another conversation is claimed while the held one waits.
    let thread = first["thread"].as_str().unwrap();
    w.apply(
        "urgent",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"urgent"}),
    );
    let urgent = apply(&w, "urgent-claim", "worker-a", poll())["delivery"].clone();
    assert_eq!(urgent["thread"], thread);
    apply(&w, "urgent-received", "worker-a", received(&urgent));
    std::thread::sleep(std::time::Duration::from_millis(2100));
    let batch = apply(&w, "due", "worker-a", poll())["delivery"].clone();
    assert_eq!(batch["thread"], held.as_str());
    assert_eq!(
        batch["messages"].as_array().unwrap().len(),
        3,
        "one batch carries the held events"
    );
    let shown = read(&w, batch["id"].as_str().unwrap());
    assert_eq!(
        shown["comments"][0]["body"],
        "Standing instruction for events"
    );
    assert_eq!(shown["omitted_earlier_comments"], 0);
    apply(&w, "due-received", "worker-a", received(&batch));
    // A person writing into the held conversation does not wait, and takes waiting events along.
    w.apply(
        "event-late",
        "unit-trigger",
        json!({"operation":"comment","thread":held,"body":"event late"}),
    );
    assert_eq!(apply(&w, "late-early", "worker-a", poll())["send"], false);
    w.apply(
        "person",
        "commander",
        json!({"operation":"comment","thread":held,"body":"What happened?"}),
    );
    let direct = apply(&w, "direct", "worker-a", poll())["delivery"].clone();
    assert_eq!(direct["messages"].as_array().unwrap().len(), 2);
    assert_eq!(
        generation(&w),
        before,
        "a hold leaves the route generation alone"
    );
    let cleared = w.apply(
        "unhold",
        "commander",
        json!({"operation":"hold","thread":held,"seconds":0,"reason":"Events now start a turn"}),
    );
    assert_eq!(cleared["result"]["previous"], 2);
}

#[test]
fn a_long_held_backlog_leaves_in_bounded_batches_and_an_unreadable_time_never_stops_delivery() {
    let w = Workspace::new();
    w.open();
    let first = apply(&w, "first", "worker-a", poll())["delivery"].clone();
    apply(&w, "first-received", "worker-a", received(&first));
    let held = w.apply("events","commander",json!({"operation":"discuss","target":{"kind":"session","id":"worker-a"},"body":"Standing instruction","session":"worker-a"}))["result"]["thread"].as_str().unwrap().to_owned();
    let opened = apply(&w, "opened", "worker-a", poll())["delivery"].clone();
    apply(&w, "opened-received", "worker-a", received(&opened));
    w.apply(
        "hold",
        "commander",
        json!({"operation":"hold","thread":held,"seconds":86400,"reason":"Events wait a day"}),
    );
    // worker-b stands in for a busy stream of automated input; its engine makes it direct, so
    // the events are written by a registered automated source instead.
    w.apply("reg-source","commander",json!({"operation":"register","session":"job-trigger","engine":"jobs","provider_session":"fixture:jobs","label":"Jobs"}));
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg("job-trigger")
            .output()
            .unwrap()
            .status
            .success()
    );
    for n in 0..55 {
        w.apply(
            &format!("job-{n}"),
            "job-trigger",
            json!({"operation":"comment","thread":held,"body":format!("job {n}")}),
        );
    }
    assert_eq!(apply(&w, "held", "worker-a", poll())["send"], false);
    // A person's message beyond the batch limit makes the conversation due; the batches then
    // leave oldest first with no further wait.
    w.apply(
        "person",
        "commander",
        json!({"operation":"comment","thread":held,"body":"Summarize these"}),
    );
    let batch = apply(&w, "batch-1", "worker-a", poll())["delivery"].clone();
    assert_eq!(batch["messages"].as_array().unwrap().len(), 50);
    let shown = read(&w, batch["id"].as_str().unwrap());
    let comments = shown["comments"].as_array().unwrap();
    assert_eq!(comments[0]["standing_instruction"], true);
    assert_eq!(
        comments.iter().filter(|c| c["selected"] == true).count(),
        50
    );
    assert_eq!(
        shown["later_comments_not_shown"], 6,
        "later input is not shown early"
    );
    assert!(
        shown["receipt_instruction"]
            .as_str()
            .unwrap()
            .contains("automated sources")
    );
    apply(&w, "batch-1-received", "worker-a", received(&batch));
    let rest = apply(&w, "batch-2", "worker-a", poll())["delivery"].clone();
    assert_eq!(rest["messages"].as_array().unwrap().len(), 6);
    let shown = read(&w, rest["id"].as_str().unwrap());
    assert_eq!(shown["omitted_earlier_comments"], 30);
    assert_eq!(
        shown["comments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["selected"] == true)
            .count(),
        6
    );
    apply(&w, "batch-2-received", "worker-a", received(&rest));
    // A stored time that cannot be read fails toward delivery, in a held or an unheld conversation.
    w.apply(
        "job-late",
        "job-trigger",
        json!({"operation":"comment","thread":held,"body":"job late"}),
    );
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_comments SET recorded_at='not a time' WHERE id='job-late'",
        [],
    )
    .unwrap();
    drop(db);
    let unreadable = apply(&w, "unreadable", "worker-a", poll());
    assert_eq!(unreadable["send"], true, "{unreadable}");
}
