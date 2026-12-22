use super::super::*;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};

pub(super) fn vault_import(w: &Workspace, document: &str) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
        .env("HOME", w.directory.path())
        .args(["vault", "import", "ac", "preview"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(document.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn ask(w: &Workspace, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "ask", "ws-request-task"])
        .args(args)
        .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
        .env("AC_SESSION_CREDENTIAL", w.credential("worker-a"))
        .env_remove("AC_REPLY_KEY")
        .output()
        .unwrap()
}

pub(super) fn post_json(url: &str, token: &str, body: Value) -> (u16, Value) {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let mut response = agent
        .post(url)
        .header("authorization", format!("Bearer {token}"))
        .send_json(body)
        .unwrap();
    let status = response.status().as_u16();
    let value: Value = response.body_mut().read_json().unwrap_or(Value::Null);
    (status, value)
}

#[test]
fn vault_secret_reference_is_validated_never_persisted_and_revealed_once_to_commander() {
    let w = Workspace::new();
    w.open();
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("manage", "commander", json!({"operation":"grant","session":"worker-a","scope":{"kind":"company"},"capabilities":["work","manage"],"source":source,"reason":"fixture"}));
    let value = "fictional-secret-token-value";
    vault_import(&w, &format!("GROK_TOKEN={value}\nOTHER=plain\n"));
    let before_requests: i64 = rusqlite::Connection::open(w.store.join("journal.sqlite3"))
        .unwrap()
        .query_row("SELECT count(*) FROM workspace_requests", [], |r| r.get(0))
        .unwrap();

    let rejected = ask(
        &w,
        &[
            &format!("Put this Grok token value {value} in the body"),
            "--option",
            "했다",
            "--secret",
            "ac",
            "preview",
            "GROK_TOKEN",
        ],
    );
    assert!(!rejected.status.success());
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&rejected.stdout),
        String::from_utf8_lossy(&rejected.stderr)
    );
    assert!(!text.contains(value));
    assert_eq!(
        rusqlite::Connection::open(w.store.join("journal.sqlite3"))
            .unwrap()
            .query_row("SELECT count(*) FROM workspace_requests", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        before_requests,
        "rejected request is not persisted"
    );

    let missing = ask(
        &w,
        &[
            "Open the console",
            "--option",
            "했다",
            "--secret",
            "ac",
            "preview",
            "MISSING",
        ],
    );
    assert!(!missing.status.success());
    let own = ask(
        &w,
        &[
            "검토 판정과 설치 결정을 기록했습니다. 설치 결정: 메인 권한으로 Install 6f17e4e7.",
            "--option",
            "했다",
        ],
    );
    assert!(
        !own.status.success(),
        "own review/install over-asking guard refuses"
    );

    let asked = ask(
        &w,
        &[
            "Open the Grok console and register the bot.",
            "--option",
            "했다",
            "--option",
            "나중에",
            "--step",
            "Open Tailscale Access controls",
            "--step",
            "Add the Grok Bot token",
            "--grounds",
            "Use the vault token.",
            "--secret",
            "ac",
            "preview",
            "GROK_TOKEN",
        ],
    );
    assert!(
        asked.status.success(),
        "{}",
        String::from_utf8_lossy(&asked.stderr)
    );
    let view = w.show();
    let q = view["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["body"] == "Open the Grok console and register the bot.")
        .unwrap()
        .clone();
    assert_eq!(
        q["steps"],
        json!(["Open Tailscale Access controls", "Add the Grok Bot token"])
    );
    assert_eq!(
        q["secret"],
        json!({"slug":"ac","destination":"preview","name":"GROK_TOKEN"})
    );
    assert!(!serde_json::to_string(&view).unwrap().contains(value));
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    for (table, column) in [
        ("workspace_questions", "document"),
        ("workspace_comments", "body"),
        ("workspace_comments", "source"),
        ("workspace_requests", "request"),
        ("workspace_requests", "receipt"),
        ("journal", "request"),
        ("journal", "receipt"),
    ] {
        let query = format!("SELECT count(*) FROM {table} WHERE {column} LIKE '%' || ?1 || '%'");
        let found: i64 = db.query_row(&query, [value], |r| r.get(0)).unwrap();
        assert_eq!(found, 0, "{table}.{column} leaked secret");
    }
    let leaked = w.command("leaked-comment", "commander", json!({"operation":"comment","thread":"ws-request-task","body":format!("token is {value}")})).output().unwrap();
    assert!(
        !leaked.status.success(),
        "referenced secret in a comment is refused"
    );
    assert!(!String::from_utf8_lossy(&leaked.stderr).contains(value));
    let count: i64 = db
        .query_row(
            "SELECT count(*) FROM workspace_comments WHERE body LIKE '%' || ?1 || '%'",
            [value],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn secret_reveal_is_concurrent_safe_commander_only_and_survives_restart() {
    let mut w = Workspace::new();
    w.open();
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("manage", "commander", json!({"operation":"grant","session":"worker-a","scope":{"kind":"company"},"capabilities":["work","manage"],"source":source,"reason":"fixture"}));
    let value = "fictional-secret-value-2";
    vault_import(&w, &format!("TOKEN='{value}'\n"));
    let asked = ask(
        &w,
        &[
            "Use the console",
            "--option",
            "했다",
            "--step",
            "Open console",
            "--secret",
            "ac",
            "preview",
            "TOKEN",
        ],
    );
    assert!(
        asked.status.success(),
        "{}",
        String::from_utf8_lossy(&asked.stderr)
    );
    let id = w.show()["questions"].as_array().unwrap().last().unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let url = format!("{}/api/secret-reveal", w.endpoint);
    let commander = fs::read_to_string(w.credential("commander")).unwrap();
    let worker = fs::read_to_string(w.credential("worker-a")).unwrap();
    let (status, refused) = post_json(&url, worker.trim(), json!({"question": id}));
    assert_eq!(status, 403, "{refused}");
    assert!(!refused.to_string().contains(value));
    let (status, _) = post_json(&url, commander.trim(), json!({"question":"missing"}));
    assert_ne!(status, 200);

    let (u1, t1, u2, t2) = (
        url.clone(),
        commander.trim().to_owned(),
        url.clone(),
        commander.trim().to_owned(),
    );
    let id1 = id.clone();
    let id2 = id.clone();
    let first = std::thread::spawn(move || post_json(&u1, &t1, json!({"question": id1})));
    let second = std::thread::spawn(move || post_json(&u2, &t2, json!({"question": id2})));
    let results = [first.join().unwrap(), second.join().unwrap()];
    let winners: Vec<_> = results
        .iter()
        .filter(|(status, body)| *status == 200 && body["value"] == value)
        .collect();
    assert_eq!(winners.len(), 1, "{results:?}");
    assert!(
        results
            .iter()
            .any(|(status, body)| *status != 200 && !body.to_string().contains(value))
    );
    let shown = w.show();
    let q = shown["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == id.as_str())
        .unwrap();
    assert_eq!(q["secret_revealed"], true);
    assert!(!serde_json::to_string(&shown).unwrap().contains(value));

    w.stop();
    w.start();
    let after = w.show();
    let q = after["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == id.as_str())
        .unwrap();
    assert_eq!(q["secret_revealed"], true);
    let restarted = format!("{}/api/secret-reveal", w.endpoint);
    let (status, body) = post_json(&restarted, commander.trim(), json!({"question": id}));
    assert_ne!(status, 200);
    assert!(!body.to_string().contains(value));
}

#[test]
fn mcp_ask_creates_the_same_question_record_visible_to_cli_and_web() {
    let w = Workspace::new();
    let main = w.apply("intent", "commander", json!({"operation":"discuss","target":{"kind":"main"},"body":"Own this product's first-use journey.","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("manage", "commander", json!({"operation":"grant","session":"worker-a","scope":{"kind":"company"},"capabilities":["work","manage"],"source":source,"reason":"fixture"}));
    let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "mcp", &w.endpoint])
        .arg(w.credential("worker-a"))
        .arg(&main)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for request in [
        json!({"jsonrpc":"2.0","method":"initialize","id":"start","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"fixture","version":"1"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"ask","arguments":{
            "key":"mcp-ask-one","body":"Grok Bot을 등록해 주세요.","options":"했다\n나중에","steps":"Grok Bot 관리 콘솔 열기\n봇 등록","grounds":"Tailscale 접근 규칙과 함께 진행합니다."
        }}}),
    ] {
        writeln!(input, "{request}").unwrap();
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let answers: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let answer = answers.iter().find(|a| a["id"] == 1).unwrap();
    assert_eq!(answer["result"]["isError"], false, "{answer:?}");
    let view = w.show();
    let q = view["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == "mcp-ask-one")
        .unwrap();
    assert_eq!(q["body"], "Grok Bot을 등록해 주세요.");
    assert_eq!(q["options"], json!(["했다", "나중에"]));
    assert_eq!(q["steps"], json!(["Grok Bot 관리 콘솔 열기", "봇 등록"]));
    assert_eq!(q["thread"], main.as_str());
    let decisions = view["decisions"].as_array().unwrap();
    assert!(decisions.iter().any(|d| d["question"] == "mcp-ask-one"));
}

#[test]
fn reveal_refuses_non_open_states_and_missing_secret_while_leak_scan_covers_every_question_field() {
    let w = Workspace::new();
    w.open();
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("manage", "commander", json!({"operation":"grant","session":"worker-a","scope":{"kind":"company"},"capabilities":["work","manage"],"source":source,"reason":"fixture"}));
    let value = "fictional-secret-field-value";
    vault_import(&w, &format!("TOKEN='{value}'\n"));
    let thread = "ws-request-task";
    let make = |key: &str, secret: bool| {
        let mut command = json!({
            "operation":"question","thread":thread,"basis":super::basis(&w, thread),
            "body":"Open the console","options":["했다","나중에"],"respondent":"commander",
            "affects":[],"supersedes":null,"steps":["Open console"]
        });
        if secret {
            command["secret"] = json!({"slug":"ac","destination":"preview","name":"TOKEN"});
        }
        w.apply(key, "worker-a", command)["result"].clone()
    };
    for (field, args) in [
        (
            "option",
            vec![
                "Open console",
                "--option",
                &format!("use {value}"),
                "--option",
                "나중에",
                "--secret",
                "ac",
                "preview",
                "TOKEN",
            ],
        ),
        (
            "step",
            vec![
                &format!("paste {value}"),
                "--option",
                "했다",
                "--secret",
                "ac",
                "preview",
                "TOKEN",
            ],
        ),
        (
            "grounds",
            vec![
                "Open console",
                "--option",
                "했다",
                "--grounds",
                &format!("token {value}"),
                "--secret",
                "ac",
                "preview",
                "TOKEN",
            ],
        ),
    ] {
        let mut command = vec!["workspace", "ask", thread];
        command.extend(args.iter().copied());
        let out = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(&command)
            .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
            .env("AC_SESSION_CREDENTIAL", w.credential("worker-a"))
            .env_remove("AC_REPLY_KEY")
            .output()
            .unwrap();
        assert!(!out.status.success(), "{field} leak must be refused");
        assert!(!String::from_utf8_lossy(&out.stderr).contains(value));
    }
    let url = format!("{}/api/secret-reveal", w.endpoint);
    let commander = fs::read_to_string(w.credential("commander")).unwrap();
    let commander = commander.trim().to_owned();

    let answered = make("secret-answered", true);
    w.apply("answer-q", "commander", json!({"operation":"answer","thread":thread,"question":answered["id"],"basis":answered["response_basis"],"body":"했다"}));
    let (status, body) = post_json(&url, &commander, json!({"question": "secret-answered"}));
    assert_ne!(status, 200, "answered: {body}");
    assert!(!body.to_string().contains(value));

    let withdrawn = make("secret-withdrawn", true);
    w.apply("withdraw-q", "worker-a", json!({"operation":"withdraw_question","thread":thread,"question":withdrawn["id"],"reason":"No longer needed"}));
    let (status, body) = post_json(&url, &commander, json!({"question": "secret-withdrawn"}));
    assert_ne!(status, 200, "withdrawn: {body}");
    assert!(!body.to_string().contains(value));

    make("secret-missing", false);
    let (status, body) = post_json(&url, &commander, json!({"question": "secret-missing"}));
    assert_ne!(status, 200, "no secret: {body}");

    let cancelled = make("secret-cancelled", true);
    w.apply(
        "cancel-q",
        "commander",
        json!({"operation":"cancel","task":thread,"expected":w.basis(),"reason":"Stop work"}),
    );
    let (status, body) = post_json(&url, &commander, json!({"question": "secret-cancelled"}));
    assert_ne!(status, 200, "cancelled work: {body}");
    assert!(!body.to_string().contains(value));

    let (status, body) = post_json(&url, &commander, json!({"question": cancelled["id"]}));
    assert_ne!(status, 200, "{body}");
    let shown = w.show();
    assert!(!serde_json::to_string(&shown).unwrap().contains(value));
}

#[test]
fn a_short_or_ordinary_referenced_value_does_not_stop_unrelated_comments() {
    let w = Workspace::new();
    w.open();
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("manage", "commander", json!({"operation":"grant","session":"worker-a","scope":{"kind":"company"},"capabilities":["work","manage"],"source":source,"reason":"fixture"}));
    vault_import(&w, "PIN=7\nWORD=production\nTOKEN=fixture9value\n");
    let thread = "ws-request-task";
    for name in ["PIN", "WORD", "TOKEN"] {
        w.apply(
            &format!("ask-{name}"),
            "worker-a",
            json!({
                "operation":"question","thread":thread,"basis":super::basis(&w, thread),
                "body":"Open the console","options":["했다","나중에"],"respondent":"commander",
                "affects":[],"alongside":true,"steps":["Open console"],
                "secret":{"slug":"ac","destination":"preview","name":name}
            }),
        );
    }
    for (index, actor) in ["commander", "worker-a"].iter().enumerate() {
        let say = |key: &str, body: &str| {
            let command = json!({"operation":"comment","thread":thread,"body":body});
            w.command(&format!("{key}-{index}"), actor, command)
                .output()
                .unwrap()
                .status
                .success()
        };
        assert!(say("plain", "At 17:07 production had 7 errors."), "{actor}");
        assert!(!say("leak", "it is fixture9value"), "{actor}");
    }
}
