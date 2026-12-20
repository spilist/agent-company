use super::super::{
    delivery::{Overlord, pane},
    success,
};
use super::Workspace;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    process::{Child, Command, Stdio},
    time::UNIX_EPOCH,
};

const TASK: &str = "ws-request-task";

fn time() -> u64 {
    UNIX_EPOCH.elapsed().unwrap().as_millis() as u64
}

fn setup() -> Workspace {
    let w = Workspace::new();
    w.apply("request", "commander", json!({"operation":"open","title":"Browser work","body":"Check the browser","requirements":"Record a real browser test.","consumer":"commander","session":null}));
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("commission","commander",json!({"operation":"commission","role":"main","sessions":["worker-a"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Fixture main"}));
    w.apply("bind","worker-a",json!({"operation":"bind","commission":"commission","generation":0,"session":"worker-a","reason":"Fixture main","evidence":[{"reference":"fixture","observation":"Session enrolled"}]}));
    w.apply("worker-c","commander",json!({"operation":"register","session":"worker-c","engine":"claude","provider_session":"fixture-worker-c","label":"Peer C"}));
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg("worker-c")
            .output()
            .unwrap()
            .status
            .success()
    );
    for session in ["worker-b", "worker-c"] {
        w.apply(&format!("grant-{session}"),"commander",json!({"operation":"grant","session":session,"scope":{"kind":"target","key":format!("task:{TASK}")},"capabilities":["work"],"source":source,"reason":"Browser fixture"}));
    }
    let policy = json!({"sessions":{"worker-b":"peer-b","worker-c":"peer-c"},
        "tasks":{(TASK):{"expected":w.basis_for(TASK),"capabilities":["gui","browser:safari"]}}});
    fs::write(w.store.join("worker-pull.json"), policy.to_string()).unwrap();
    fs::write(
        w.store.join("worker-local.json"),
        json!([{"host":"controller","checked_at":time(),"agents":{}},["peer-b","peer-c"]])
            .to_string(),
    )
    .unwrap();
    w
}

fn offer(id: &str) -> Value {
    let at = time();
    json!({"survey":{"host":format!("peer-{id}"),"checked_at":at,"agents":{"claude":{"profile":"recognized","observer":true,"configured":true,"quota":{"updated_at":at,"positive":true,"reset_at":null}}}},
    "capabilities":["gui","browser:safari"],"free_slots":1,"agent":"claude",
    "provider_session":format!("fixture-worker-{id}"),"repositories":["ac"]})
}
fn pull(w: &Workspace, id: &str, offer: &Value) -> Child {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "pull"])
        .arg(&w.store)
        .arg(&w.endpoint)
        .arg(w.credential("worker-a"))
        .arg(format!("worker-{id}"))
        .env("HOME", w.directory.path())
        .env("AC_SLOTS", w.directory.path().join("slots"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(offer.to_string().as_bytes())
        .unwrap();
    child
}
fn idle(w: &Workspace, offer: Value) {
    assert_eq!(
        success(pull(w, "b", &offer).wait_with_output().unwrap())["act"],
        "idle"
    );
}
fn enable(w: &Workspace) {
    w.apply("seat-on","commander",json!({"operation":"seat_loop","enabled":true,"skip":[],"reason":"Allow peer pickup","expected":0}));
}

#[test]
fn peer_pull_requires_live_facts_matching_capabilities_and_an_enabled_loop() {
    let w = setup();
    let original = w.show()["threads"][0]["session"].clone();
    idle(&w, offer("b"));
    enable(&w);
    let mut old = offer("b");
    old["survey"]["checked_at"] = json!(time() - 30001);
    idle(&w, old);
    let mut reset = offer("b");
    reset["survey"]["agents"]["claude"]["quota"]["reset_at"] = json!(time() - 1);
    idle(&w, reset);
    for (field, value) in [
        ("capabilities", json!(["gui"])),
        ("repositories", json!([])),
        ("free_slots", json!(0)),
    ] {
        let mut wrong = offer("b");
        wrong[field] = value;
        idle(&w, wrong);
    }
    assert!(!pull(&w, "b", &offer("c")).wait().unwrap().success());
    w.apply("skip","commander",json!({"operation":"seat_loop","enabled":true,"skip":["claude"],"reason":"Exclude this CLI","expected":1}));
    idle(&w, offer("b"));
    w.apply("restore","commander",json!({"operation":"seat_loop","enabled":true,"skip":[],"reason":"Restore CLI","expected":2}));
    w.apply(
        "revoke",
        "commander",
        json!({"operation":"revoke","grant":"grant-worker-b","reason":"Remove work authority"}),
    );
    idle(&w, offer("b"));
    let mut local = Command::new(env!("CARGO_BIN_EXE_ac"));
    let out = local
        .args(["worker", "start"])
        .arg(&w.store)
        .arg(&w.endpoint)
        .arg(w.credential("worker-a"))
        .args(["local", TASK, "%1"])
        .env("HOME", w.directory.path())
        .env("AC_SLOTS", w.directory.path().join("slots"))
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&out.stderr).contains("reserved for peer pickup"));
    assert_eq!(w.show()["threads"][0]["session"], original);
}

#[test]
fn peer_pull_lost_assignment_and_report_replies_do_not_start_a_second_worker() {
    let mut w = setup();
    enable(&w);
    // The callers lose both replies. The only recovery input is the workspace after restart.
    let mut first = pull(&w, "b", &offer("b"));
    let mut second = pull(&w, "c", &offer("c"));
    for child in [&mut first, &mut second] {
        let out = child.wait().unwrap();
        assert!(
            out.success(),
            "{out:?}, {:?}",
            child.stderr.take().map(std::io::read_to_string)
        );
    }
    w.stop();
    w.start();
    let view = w.show();
    let owner = view["threads"][0]["session"].as_str().unwrap();
    let other = if owner == "worker-b" {
        "worker-c"
    } else {
        "worker-b"
    };
    assert_eq!(view["journal"]["tasks"][0]["state"]["phase"], "ready");
    assert_eq!(view["journal"]["tasks"][0]["state"]["revision"], 2);
    for id in ["b", "c"] {
        assert_eq!(
            success(pull(&w, id, &offer(id)).wait_with_output().unwrap())["act"],
            "idle"
        );
    }
    let take = json!({"operation":"take","task":TASK,"expected":w.basis()});
    w.reject("wrong-session", other, take.clone());
    w.apply("claim", owner, take);
    idle(&w, offer("b"));
    let report = json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":"ws-claim","summary":"Browser check delivered","evidence":[{"reference":"fixture","observation":"Result recorded"}]});
    assert!(
        w.command("report", owner, report.clone())
            .stdout(Stdio::null())
            .status()
            .unwrap()
            .success()
    );
    w.apply("report", owner, report);
    let view = w.show();
    let task = &view["journal"]["tasks"][0];
    assert_eq!(task["sorties"].as_array().unwrap().len(), 1);
    assert_eq!(task["reports"].as_array().unwrap().len(), 1);
    assert_eq!(task["state"]["phase"], "reported");
    w.apply("assessment","commander",json!({"operation":"assess","task":TASK,"expected":w.basis(),"report":"ws-report","verdict":"accept","summary":"Browser result reviewed.","evidence":[{"reference":"fixture","observation":"Counterexample: Multiple reports appeared.\nRuled out by replaying one report and checking the journal."}]}));
    assert_eq!(
        w.show()["journal"]["tasks"][0]["state"]["phase"],
        "accepted"
    );
    assert!(
        view["seat"]["machines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["agents"]
                .as_array()
                .unwrap()
                .iter()
                .any(|a| a["last"]["task"] == TASK))
    );
}

#[test]
fn peer_pull_offer_requires_an_exact_idle_pane_and_omits_checkout_paths() {
    let w = Workspace::new();
    let stand = Overlord::start(&w, vec![]);
    let root = w.directory.path();
    let checkout = root.join("ac-checkout");
    fs::create_dir_all(&checkout).unwrap();
    fs::write(
        root.join("repositories.json"),
        json!({"ac": checkout}).to_string(),
    )
    .unwrap();
    fs::write(root.join("agents.json"), "[]").unwrap();
    let check = || {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["worker", "offer", "native", "gui"])
            .env(
                "AC_OVERLORD",
                fs::read_to_string(root.join("overlord")).unwrap(),
            )
            .env("HOME", root)
            .env("AC_REPOSITORIES", root.join("repositories.json"))
            .env("AC_WORKER_AGENTS", root.join("agents.json"))
            .env("AC_SLOTS", root.join("slots"))
            .output()
            .unwrap()
    };
    assert!(!check().status.success());
    let idle = pane(
        "%1",
        "codex",
        "native",
        "idle",
        json!({"task":{"finished_at":1}}),
    );
    stand.set(vec![idle.clone(), idle.clone()]);
    assert!(!check().status.success());
    stand.set(vec![idle]);
    let value = success(check());
    assert_eq!(value["repositories"], json!(["ac"]));
    assert_eq!(value["capabilities"], json!(["gui"]));
    assert!(value["free_slots"].as_u64().unwrap() > 0);
    assert!(!value.to_string().contains(env!("CARGO_MANIFEST_DIR")));
}

#[test]
fn an_idle_peer_session_can_take_ready_work_without_a_manual_pull_policy() {
    let w = setup();
    enable(&w);
    fs::remove_file(w.store.join("worker-pull.json")).unwrap();
    let assigned = success(pull(&w, "b", &offer("b")).wait_with_output().unwrap());
    assert_eq!(assigned["act"], "assigned");
    assert_eq!(assigned["task"], TASK);
}

#[test]
fn a_returned_rejected_peer_task_is_reworked_by_the_latest_taker_and_never_taken_before_the_return()
{
    let w = setup();
    enable(&w);
    fs::remove_file(w.store.join("worker-pull.json")).unwrap();
    w.apply("reviewer","commander",json!({"operation":"register","session":"reviewer-1","engine":"codex","provider_session":"fixture-reviewer-1","label":"reviewer-1"}));
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg("reviewer-1")
            .output()
            .unwrap()
            .status
            .success()
    );
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("reviewer-grant","commander",json!({"operation":"grant","session":"reviewer-1","scope":{"kind":"target","key":format!("task:{TASK}")},"capabilities":["assess"],"source":source,"reason":"Designated for this goal."}));
    w.apply("designate","commander",json!({"operation":"revise","task":TASK,"expected":w.basis(),"title":"Browser work","requirements":"Record a real browser test.","consumer":"reviewer-1","reason":"Independent review."}));
    let inbox = |who: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "inbox"])
            .arg(&w.endpoint)
            .arg(w.credential(who))
            .arg(who)
            .output()
            .unwrap();
        let view: Value = serde_json::from_slice(&out.stdout).unwrap();
        view["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["state"]["phase"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let first = success(pull(&w, "b", &offer("b")).wait_with_output().unwrap());
    assert_eq!(first["act"], "assigned");
    let owner = w.show()["threads"][0]["session"]
        .as_str()
        .unwrap()
        .to_owned();
    let sortie = w.apply(
        "first-take",
        &owner,
        json!({"operation":"take","task":TASK,"expected":w.basis()}),
    )["result"]["key"]
        .clone();
    w.apply("first-report",&owner,json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":sortie,"summary":"Wrong result.","evidence":[{"reference":"fixture","observation":"Wrong."}]}));
    assert_eq!(inbox("reviewer-1"), ["reported"]);
    w.apply("reject","reviewer-1",json!({"operation":"assess","task":TASK,"expected":w.basis(),"report":"ws-first-report","verdict":"reject","summary":"Wrong browser result.","evidence":[{"reference":"fixture","observation":"Wrong."}]}));
    assert_eq!(inbox("reviewer-1"), Vec::<String>::new());

    let early = success(pull(&w, "c", &offer("c")).wait_with_output().unwrap());
    assert_eq!(
        early["act"], "idle",
        "a rejected task is not taken from its owner: {early}"
    );
    assert_eq!(w.show()["threads"][0]["session"], owner.as_str());
    let generation = w.show()["threads"][0]["generation"].clone();
    w.apply(
        "return",
        "worker-a",
        json!({"operation":"return_thread","thread":TASK,"generation":generation,"session":owner}),
    );
    let again = success(pull(&w, "c", &offer("c")).wait_with_output().unwrap());
    assert_eq!(again["task"], TASK, "{again}");
    let latest = w.show()["threads"][0]["session"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(
        latest, owner,
        "the corrected request moves to the latest taker"
    );
    w.reject(
        "old-taker",
        &owner,
        json!({"operation":"take","task":TASK,"expected":w.basis()}),
    );
    let taken = w.apply(
        "second-take",
        &latest,
        json!({"operation":"take","task":TASK,"expected":w.basis()}),
    );
    assert_eq!(taken["result"]["verdict"]["verdict"], "reject");
    w.apply("second-report",&latest,json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":taken["result"]["key"],"summary":"Corrected result.","evidence":[{"reference":"fixture","observation":"Corrected."}]}));
    assert_eq!(inbox("reviewer-1"), ["reported"]);
    w.apply("accept","reviewer-1",json!({"operation":"assess","task":TASK,"expected":w.basis(),"report":"ws-second-report","verdict":"accept","summary":"Browser result reviewed.","evidence":[{"reference":"fixture","observation":"Counterexample: The wrong browser result stays.\nRuled out by the corrected report."}]}));
    assert_eq!(
        w.show()["journal"]["tasks"][0]["state"]["phase"],
        "accepted"
    );
}
