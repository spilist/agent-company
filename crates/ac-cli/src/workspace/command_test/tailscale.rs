#[path = "tailscale_plan_binding.rs"]
mod plan_binding;
#[path = "tailscale_recovery.rs"]
mod recovery;
#[path = "tailscale_api.rs"]
mod tailscale_api;
use self::tailscale_api::FakeApi;
use super::*;
use std::{
    io::Write,
    process::{Output, Stdio},
    thread,
    time::{Duration, Instant},
};

const THREAD: &str = "ws-request-task";

fn cli(w: &Workspace, api: &FakeApi, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(args)
        .env("HOME", w.directory.path())
        .env("AC_TAILSCALE_API", &api.url)
        .output()
        .unwrap()
}

fn import_credentials(w: &Workspace, id: &str, secret: &str) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["vault", "import", "ac", "tailscale"])
        .env("HOME", w.directory.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let document =
        format!("TAILSCALE_OAUTH_CLIENT_ID={id}\nTAILSCALE_OAUTH_CLIENT_SECRET={secret}\n");
    let mut input = child.stdin.take().unwrap();
    input.write_all(document.as_bytes()).unwrap();
    drop(input);
    assert!(child.wait().unwrap().success());
}

fn seed_vault(w: &Workspace) {
    import_credentials(w, "fixture-client", "fixture-secret-123");
}

fn propose_on(w: &Workspace, api: &FakeApi, thread: &str, kind: &str, rest: &[&str]) -> Output {
    let credential = w.credential("commander");
    let to = [&w.endpoint, credential.to_str().unwrap(), thread];
    cli(
        w,
        api,
        &[&["tailscale", kind, "propose"], &to, rest].concat(),
    )
}

fn propose(w: &Workspace, api: &FakeApi, port: &str) -> Value {
    let out = propose_on(w, api, THREAD, "acl", &["tag:grokbot", "svc:ac", port]);
    printed(out)
}

fn printed(out: Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn id_of(printed: &Value) -> &str {
    printed["question"].as_str().unwrap()
}

fn replacement(w: &Workspace, old: &str) -> String {
    let mut found = None;
    let opened = wait_until(|| {
        let shown = w.show();
        let next = shown["questions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|one| one["thread"] == THREAD && one["current"] == true && one["id"] != old);
        found = next.map(|one| one["id"].as_str().unwrap().to_owned());
        found.is_some()
    });
    assert!(opened, "no new current decision replaced {old}");
    found.unwrap()
}

fn noticed(w: &Workspace, text: &str) -> bool {
    let shown = w.show();
    shown["comments"]
        .as_array()
        .unwrap()
        .iter()
        .any(|one| one["actor"] == "controller" && one["body"].as_str().unwrap().contains(text))
}

fn without_secrets(text: &str) {
    assert!(!text.contains("fixture-secret-123") && !text.contains("fixture-token"));
}

fn server_log(w: &Workspace) -> String {
    std::fs::read_to_string(w.directory.path().join("server.stderr")).unwrap()
}

fn started(api: &FakeApi) -> Workspace {
    let mut w = Workspace::new();
    std::fs::write(w.directory.path().join("tailscale-api"), &api.url).unwrap();
    w.stop();
    w.start();
    w.open();
    w
}

fn question(w: &Workspace, id: &str) -> Value {
    w.show()["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|question| question["id"] == id)
        .cloned()
        .unwrap()
}

fn wait_until(mut ready: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(12);
    while Instant::now() < deadline {
        if ready() {
            return true;
        }
        thread::sleep(Duration::from_millis(250));
    }
    false
}

fn wait_for_acl(w: &Workspace, api: &FakeApi, thread: &str, count: usize, port: u16, text: &str) {
    let grant = json!({"src": ["tag:grokbot"], "dst": ["svc:ac"], "ip": [format!("tcp:{port}")]});
    let shown = format!("`tcp:{port}`");
    assert!(
        wait_until(|| {
            api.policy()["grants"]
                .as_array()
                .is_some_and(|grants| grants.len() == count && grants.contains(&grant))
                && w.show()["comments"].as_array().unwrap().iter().any(|c| {
                    let body = c["body"].as_str().unwrap();
                    c["actor"] == "controller"
                        && c["thread"] == thread
                        && body.contains(&shown)
                        && body.contains(text)
                })
        }),
        "expected {count} grants with {shown} and a controller notice \"{text}\" on {thread}"
    );
}

fn answer(w: &Workspace, id: &str, body: &str) -> Value {
    let question = question(w, id);
    w.apply(
        &format!("answer-{id}"),
        "commander",
        json!({"operation":"answer","thread":question["thread"],"question":id,"basis":question["response_basis"],"body":body}),
    )
}

#[test]
fn tailscale_board_decision_applies_with_conflict_recovery_and_secret_boundary() {
    let initial = json!({
        "acls": [{"action":"accept","src":["tag:grokbot"],"dst":["100.64.0.1:10000"]}],
        "tagOwners": {"tag:grokbot": ["autogroup:admin"]},
        "groups": {"group:ops": ["member"]}
    });
    let api = FakeApi::start(initial.clone());
    let w = started(&api);
    let machine = ["tag:grokbot", "device", "10000"];
    let bad = propose_on(&w, &api, THREAD, "acl", &machine);
    assert!(
        !bad.status.success(),
        "a machine name cannot be a service destination"
    );
    assert_eq!(w.show()["questions"], json!([]));
    seed_vault(&w);
    let proposed = propose(&w, &api, "10000");
    assert_eq!(proposed["state"], "proposed");
    let first = id_of(&proposed);
    assert_eq!(id_of(&propose(&w, &api, "10000")), first);
    let asked = question(&w, first);
    let grounds = asked["grounds"].as_str().unwrap();
    assert!(grounds.contains("svc:ac") && grounds.contains("tcp:10000"));
    assert_eq!(asked["options"], json!(["적용", "나중에"]));
    assert_eq!(api.policy(), initial);
    without_secrets(&w.show().to_string());
    without_secrets(&proposed.to_string());
    api.add_concurrent_change();
    answer(&w, first, "적용");
    let second = replacement(&w, first);
    let mut expected = initial;
    expected["hosts"] = json!({"other": "100.64.0.9"});
    assert_eq!(api.policy(), expected, "overwrite must be refused");
    assert!(noticed(&w, "덮어쓰지 않았"));
    let asked = question(&w, &second);
    assert!(asked["grounds"].as_str().unwrap().contains("svc:ac"));
    answer(&w, &second, "적용");
    wait_for_acl(&w, &api, THREAD, 1, 10000, "적용했습니다");
    expected["grants"] = json!([{"src":["tag:grokbot"],"dst":["svc:ac"],"ip":["tcp:10000"]}]);
    assert_eq!(api.policy(), expected);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    for stored in [
        "SELECT group_concat(coalesce(request,'') || coalesce(receipt,''),'') FROM workspace_requests",
        "SELECT group_concat(document,'') FROM workspace_tailscale_plans",
    ] {
        let text: String = db.query_row(stored, [], |row| row.get(0)).unwrap();
        without_secrets(&text);
    }
    without_secrets(&server_log(&w));
    let state = api.state.lock().unwrap();
    let sent = |form: &String| form.contains("fixture-secret-123");
    assert!(state.oauth_forms.iter().any(sent));
    let carried = |header: &String| header == "Bearer fixture-token";
    assert!(state.auth_headers.iter().all(carried));
}

#[test]
fn recognized_commander_reply_applies_and_session_answer_is_rejected() {
    let api = FakeApi::start(json!({"acls": []}));
    let w = started(&api);
    let discuss = |key, body| {
        let command =
            json!({"operation":"discuss","target":{"kind":"main"},"body":body,"session":null});
        let opened = w.apply(key, "commander", command);
        opened["result"]["thread"].as_str().unwrap().to_owned()
    };
    let one = |list: &str, id: &str| {
        let shown = w.show();
        let mut all = shown[list].as_array().unwrap().iter();
        all.find(|one| one["id"] == id).unwrap().clone()
    };
    let main_thread = discuss("own-main", "Own the product's first-use journey.");
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        "commission",
        "commander",
        json!({"operation":"commission","role":"main","sessions":["worker-a"],"scope":{"kind":"company"},"capabilities":["create","work","manage","assess","publish"],"source":source,"reason":"fixture main"}),
    );
    w.apply(
        "bind-main",
        "worker-a",
        json!({"operation":"bind","commission":"commission","generation":0,"session":"worker-a","reason":"fixture bind","evidence":[{"reference":"fixture","observation":"Enrolled session bound."}]}),
    );
    seed_vault(&w);
    let rule = ["tag:grokbot", "svc:ac", "10000"];
    let proposed = printed(propose_on(&w, &api, &main_thread, "acl", &rule));
    let qid = id_of(&proposed);
    let basis = question(&w, qid)["response_basis"].clone();
    let refused = |key, actor, command| {
        let output = w.command(key, actor, command).output().unwrap();
        assert!(!output.status.success(), "{key}");
    };
    refused(
        "session-answer",
        "worker-a",
        json!({"operation":"answer","thread":main_thread,"question":qid,"basis":basis,"body":"적용"}),
    );
    assert_eq!(api.policy().get("grants"), None);
    w.apply(
        "commander-reply",
        "commander",
        json!({"operation":"comment","thread":main_thread,"body":"적용해 주세요"}),
    );
    let digest = one("comments", "commander-reply")["source"]["snapshot"].clone();
    let basis = one("threads", &main_thread)["basis"].clone();
    w.apply(
        "recognize",
        "worker-a",
        json!({"operation":"recognize_answer","thread":main_thread,"question":qid,"basis":basis,"comment":"commander-reply","digest":digest,"choice":"적용","rationale":"사령관이 적용을 명확히 말했다"}),
    );
    wait_for_acl(&w, &api, &main_thread, 1, 10000, "적용했습니다");
    let other = discuss("attempt-basis", "second");
    let basis = one("threads", &other)["basis"].clone();
    refused(
        "session-respondent",
        "commander",
        json!({"operation":"question","thread":other,"basis":basis,"body":"Apply?","options":["적용","나중에"],"respondent":"worker-a","affects":[],"supersedes":null,"tailscale":{"kind":"acl","source":"tag:grokbot","service":"svc:ac","port":10000,"base_etag":"\"v1\""}}),
    );
}

#[test]
fn missing_or_rejected_oauth_repeats_the_exact_steps_and_continues_once_the_vault_has_it() {
    let api = FakeApi::start(json!({"acls": []}));
    let w = started(&api);
    let opened = propose(&w, &api, "10000");
    assert_eq!(opened["state"], "needs_oauth");
    let card = question(&w, id_of(&opened));
    let grounds = card["grounds"].as_str().unwrap();
    for needed in [
        "console.tailscale.com/admin/settings/trust-credentials",
        "policy_file",
        "devices:posture_attributes",
        "devices:core:read",
        "ac vault set ac tailscale",
    ] {
        assert!(grounds.contains(needed), "missing {needed} in {grounds}");
    }
    assert_eq!(card["options"], json!(["했다", "나중에"]));
    answer(&w, id_of(&opened), "했다");
    assert!(wait_until(|| noticed(&w, "아직 없습니다")));
    assert!(noticed(&w, "ac vault set ac tailscale"));
    let shown = w.show();
    let mut asked = shown["questions"].as_array().unwrap().iter();
    assert!(asked.all(|question| question["current"] == false));
    assert_eq!((api.oauth_count(), api.auth_count()), (0, 0));

    import_credentials(&w, "wrong", "wrong");
    let again = propose(&w, &api, "10000");
    assert_eq!(again["state"], "needs_oauth");
    let card = question(&w, id_of(&again));
    let grounds = card["grounds"].as_str().unwrap();
    assert!(grounds.contains("HTTP 401") && grounds.contains("ac vault set ac tailscale"));
    assert_eq!((api.oauth_count(), api.auth_count()), (1, 0));
    seed_vault(&w);
    answer(&w, id_of(&again), "했다");
    let acl = replacement(&w, id_of(&again));
    let card = question(&w, &acl);
    assert!(card["grounds"].as_str().unwrap().contains("svc:ac"));
    assert_eq!(api.policy().get("grants"), None);
    answer(&w, &acl, "적용");
    wait_for_acl(&w, &api, THREAD, 1, 10000, "적용했습니다");
}
