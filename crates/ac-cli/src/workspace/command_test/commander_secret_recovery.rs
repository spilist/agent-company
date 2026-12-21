use super::super::*;
use super::secret::{post_json, vault_import};
use serde_json::{Value, json};
use std::{fs, io::Write, net::TcpStream, time::Duration};

const VALUE: &str = "fictional-recovery-secret-value";

fn fixture() -> Workspace {
    let w = Workspace::new();
    w.open();
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("manage", "commander", json!({"operation":"grant","session":"worker-a","scope":{"kind":"company"},"capabilities":["work","manage"],"source":source,"reason":"fixture"}));
    vault_import(&w, &format!("TOKEN='{VALUE}'\n"));
    w
}

fn ask(w: &Workspace, key: &str, supersedes: Option<&str>) {
    let thread = "ws-request-task";
    w.apply(key, "worker-a", json!({
        "operation":"question","thread":thread,"basis":super::basis(w, thread),
        "body":format!("Open the console for {key}"),"options":["했다","나중에"],"respondent":"commander",
        "affects":[],"supersedes":supersedes,"alongside":supersedes.is_none(),"steps":["Open console"],
        "secret":{"slug":"ac","destination":"preview","name":"TOKEN"}
    }));
}

fn view(w: &Workspace, id: &str) -> Value {
    let shown = w.show();
    assert!(!serde_json::to_string(&shown).unwrap().contains(VALUE));
    shown["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == id)
        .unwrap_or_else(|| panic!("{id} missing from {}", shown["questions"]))
        .clone()
}

fn step(w: &Workspace, id: &str, step: &str) -> (u16, Value) {
    let commander = fs::read_to_string(w.credential("commander")).unwrap();
    let url = format!("{}/api/secret-reveal", w.endpoint);
    post_json(
        &url,
        commander.trim(),
        json!({"question": id, "step": step}),
    )
}

fn refused(w: &Workspace, id: &str, name: &str, state: &str) {
    let (status, body) = step(w, id, name);
    assert_eq!(status, 409, "{name} on {id}: {body}");
    assert_eq!(body["reveal"], state, "{name} on {id}: {body}");
    assert!(!body.to_string().contains(VALUE));
}

fn closed(w: &Workspace, id: &str) {
    for name in ["reveal", "recover", "shown"] {
        let (status, body) = step(w, id, name);
        assert_ne!(status, 200, "{name} on closed {id}: {body}");
        assert!(!body.to_string().contains(VALUE));
    }
}

fn issue_and_lose_response(w: &Workspace, id: &str) {
    let commander = fs::read_to_string(w.credential("commander")).unwrap();
    let rest = w.endpoint.strip_prefix("http://").unwrap();
    let (host, prefix) = rest.split_once('/').unwrap();
    let body = json!({"question": id}).to_string();
    let mut stream = TcpStream::connect(host).unwrap();
    write!(stream, "POST /{prefix}/api/secret-reveal HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", commander.trim(), body.len()).unwrap();
    for _ in 0..200 {
        if view(w, id)["secret_revealed"] == true {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    drop(stream);
    assert_eq!(
        view(w, id)["secret_revealed"],
        true,
        "server recorded the issue"
    );
}

#[test]
fn a_reveal_lost_after_commit_is_recovered_until_the_commander_confirms_holding_it() {
    let w = fixture();
    ask(&w, "lost", None);
    issue_and_lose_response(&w, "lost");
    let q = view(&w, "lost");
    assert_eq!(
        (q.get("secret_shown"), q.get("secret_recoveries")),
        (None, None)
    );
    refused(&w, "lost", "reveal", "issued");

    let (status, body) = step(&w, "lost", "recover");
    assert_eq!(
        (status, &body["value"], &body["recoveries"]),
        (200, &json!(VALUE), &json!(1))
    );
    assert_eq!(view(&w, "lost")["secret_recoveries"], 1);
    assert_eq!(step(&w, "lost", "recover").1["recoveries"], 2);
    let start = std::sync::Arc::new(std::sync::Barrier::new(2));
    let racers: Vec<_> = (0..2)
        .map(|_| {
            let (endpoint, key, start) = (
                w.endpoint.clone(),
                fs::read_to_string(w.credential("commander")).unwrap(),
                start.clone(),
            );
            std::thread::spawn(move || {
                start.wait();
                post_json(
                    &format!("{endpoint}/api/secret-reveal"),
                    key.trim(),
                    json!({"question":"lost","step":"recover"}),
                )
            })
        })
        .collect();
    let both: Vec<_> = racers.into_iter().map(|t| t.join().unwrap()).collect();
    assert!(
        both.iter().all(|(s, b)| *s == 200 && b["value"] == VALUE),
        "{both:?}"
    );
    assert_eq!(view(&w, "lost")["secret_recoveries"], 4);

    let (endpoint, key) = (
        w.endpoint.clone(),
        fs::read_to_string(w.credential("commander")).unwrap(),
    );
    let racer = std::thread::spawn(move || {
        post_json(
            &format!("{endpoint}/api/secret-reveal"),
            key.trim(),
            json!({"question":"lost","step":"recover"}),
        )
    });
    let (status, body) = step(&w, "lost", "shown");
    assert_eq!((status, &body["reveal"]), (200, &json!("shown")), "{body}");
    assert!(body.get("value").is_none());
    let (status, body) = racer.join().unwrap();
    assert!(
        status == 200 && body["value"] == VALUE || status == 409 && body["reveal"] == "shown",
        "{status} {body}"
    );
    assert_eq!(
        step(&w, "lost", "shown").0,
        200,
        "confirmation is idempotent"
    );
    assert_eq!(view(&w, "lost")["secret_shown"], true);
    refused(&w, "lost", "recover", "shown");
    refused(&w, "lost", "reveal", "shown");

    let journal = fs::read(w.store.join("journal.sqlite3")).unwrap();
    assert!(
        !journal
            .windows(VALUE.len())
            .any(|bytes| bytes == VALUE.as_bytes())
    );
}

#[test]
fn recovery_never_starts_from_nothing_and_closes_with_the_question() {
    let w = fixture();
    ask(&w, "early", None);
    refused(&w, "early", "shown", "none");
    refused(&w, "early", "recover", "none");
    let (status, body) = step(&w, "early", "reveal");
    assert_eq!(
        (status, &body["value"]),
        (200, &json!(VALUE)),
        "a stray confirmation must not spend the reveal"
    );

    let worker = fs::read_to_string(w.credential("worker-a")).unwrap();
    let url = format!("{}/api/secret-reveal", w.endpoint);
    let (status, body) = post_json(
        &url,
        worker.trim(),
        json!({"question":"early","step":"recover"}),
    );
    assert_eq!(status, 403, "{body}");

    let thread = "ws-request-task";
    for id in ["answered", "withdrawn", "replaced", "cancelled"] {
        ask(&w, id, None);
        issue_and_lose_response(&w, id);
    }
    let q = view(&w, "answered");
    w.apply("answer-q", "commander", json!({"operation":"answer","thread":thread,"question":"answered","basis":q["response_basis"],"body":"했다"}));
    closed(&w, "answered");
    w.apply("withdraw-q", "worker-a", json!({"operation":"withdraw_question","thread":thread,"question":"withdrawn","reason":"No longer needed"}));
    closed(&w, "withdrawn");
    ask(&w, "replacement", Some("replaced"));
    closed(&w, "replaced");
    assert_eq!(step(&w, "cancelled", "recover").0, 200);
    w.apply(
        "cancel-q",
        "commander",
        json!({"operation":"cancel","task":thread,"expected":w.basis(),"reason":"Stop work"}),
    );
    closed(&w, "cancelled");
    closed(&w, "replacement");
}

#[test]
fn mixed_alongside_correction_keeps_an_issued_secret_recoverable_until_confirmed() {
    let w = fixture();
    let thread = "ws-request-task";
    let make =
        |key: &str, body: &str, respondent: &str, alongside: bool, supersedes: Option<&str>| {
            let mut command = json!({
                "operation":"question","thread":thread,"basis":super::basis(&w, thread),
                "body":body,"options":["했다","나중에"],"respondent":respondent,
                "affects":[],"alongside":alongside,"steps":["Open console"],
                "secret":{"slug":"ac","destination":"preview","name":"TOKEN"}
            });
            if let Some(target) = supersedes {
                command["supersedes"] = json!(target);
            }
            w.apply(key, "worker-a", command)["result"].clone()
        };
    make("mixed-a", "Open console for A", "commander", false, None);
    make("mixed-b", "Open console for B", "commander", true, None);
    let corrected = make(
        "mixed-b-fixed",
        "Open console for B again",
        "commander",
        false,
        Some("mixed-b"),
    );
    assert_eq!(corrected["alongside"], true, "{corrected}");
    w.apply(
        "answer-b-fixed",
        "commander",
        json!({
            "operation":"answer","thread":thread,"question":"mixed-b-fixed",
            "basis":corrected["response_basis"],"body":"했다"
        }),
    );
    let later = w.apply(
        "mixed-c",
        "worker-a",
        json!({
            "operation":"question","thread":thread,"basis":super::basis(&w, thread),
            "body":"Worker question after the correction?","options":["예","아니오"],
            "respondent":"worker-a","affects":[],"alongside":false
        }),
    )["result"]
        .clone();
    assert_eq!(later["alongside"], true, "{later}");
    assert!(later["supersedes"].is_null(), "{later}");
    assert_eq!(view(&w, "mixed-a")["state"], "yours");
    issue_and_lose_response(&w, "mixed-a");
    refused(&w, "mixed-a", "reveal", "issued");
    let (status, body) = step(&w, "mixed-a", "recover");
    assert_eq!(
        (status, &body["value"], &body["recoveries"]),
        (200, &json!(VALUE), &json!(1))
    );
    assert_eq!(view(&w, "mixed-a")["secret_recoveries"], 1);
    let (status, body) = step(&w, "mixed-a", "shown");
    assert_eq!((status, &body["reveal"]), (200, &json!("shown")), "{body}");
    refused(&w, "mixed-a", "recover", "shown");
    assert_eq!(view(&w, "mixed-a")["secret_shown"], true);
}
