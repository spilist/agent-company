#![cfg(target_os = "linux")]
use super::Workspace;
use super::independent_result_test::{assess, grant, open, report, session, take, task};
use serde_json::{Value, json};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// A stand-in CLI that keeps its prompt, then runs whatever `then` holds.
fn fixture(root: &Path) {
    let (repo, bin) = (root.join("repo"), root.join("bin"));
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    for args in [
        &["init", "-q"][..],
        &[
            "-c",
            "user.name=T",
            "-c",
            "user.email=fixture",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "init",
        ][..],
    ] {
        let git = Command::new("git").arg("-C").arg(&repo).args(args).status();
        assert!(git.unwrap().success());
    }
    let fake = bin.join("codex");
    std::fs::write(
        &fake,
        format!(
            concat!(
                "#!",
                "/bin/sh\n",
                "for line; do :; done\nprintf '%s\\n=turn=\\n' \"$line\" >> {root}/prompts\n. {root}/then\n"
            ),
            root = root.display()
        ),
    )
    .unwrap();
    then(root, "");
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn then(root: &Path, script: &str) {
    std::fs::write(root.join("then"), script).unwrap();
}

fn turns(root: &Path) -> Vec<String> {
    std::fs::read_to_string(root.join("prompts"))
        .unwrap_or_default()
        .split("\n=turn=\n")
        .filter(|turn| !turn.is_empty())
        .map(str::to_owned)
        .collect()
}

fn start(w: &Workspace, root: &Path, actor: &str) -> Child {
    let path = format!(
        "{}:{}",
        root.join("bin").display(),
        std::env::var("PATH").unwrap()
    );
    Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "cron"])
        .arg(root.join(format!("state-{actor}")))
        .arg(&w.endpoint)
        .arg(w.credential(actor))
        .arg(root.join("repo"))
        .arg("codex")
        .env("PATH", path)
        .env("AC_SLOTS", root.join("slots"))
        .env("AC_SLOT_COUNT", "3")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn answer(child: Child) -> Value {
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn wake(w: &Workspace, root: &Path, actor: &str) -> Value {
    answer(start(w, root, actor))
}

fn offered(w: &Workspace, actor: &str) -> Vec<String> {
    let out = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "select", &w.endpoint])
        .arg(w.credential(actor))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let view: Value = serde_json::from_slice(&out.stdout).unwrap();
    view["assess"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["task"].as_str().unwrap().to_owned())
        .collect()
}

fn shown(w: &Workspace) -> Vec<String> {
    w.show()["conditions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["subject"].as_str().unwrap().to_owned())
        .collect()
}

/// A task delivered by `worker` that names `judge`, who holds `assess` on it.
fn reported(w: &Workspace, key: &str, worker: &str, judge: &str) -> String {
    let id = open(w, key, worker, judge);
    grant(w, &format!("{key}-work"), worker, &id, json!(["work"]));
    grant(w, &format!("{key}-assess"), judge, &id, json!(["assess"]));
    let taken = take(w, &format!("{key}-take"), worker, &id);
    report(
        w,
        &format!("{key}-report"),
        worker,
        &id,
        &taken["key"],
        "Delivered.",
    );
    id
}

fn comment(w: &Workspace, key: &str, id: &str) {
    w.apply(
        key,
        "commander",
        json!({"operation":"comment","thread":id,"body":"Correction: deliver the other one."}),
    );
}

#[test]
fn a_judge_wake_takes_the_waiting_report_before_new_work_and_shows_what_it_leaves_unjudged() {
    let w = Workspace::new();
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    fixture(root);
    session(&w, "judge");
    let id = reported(&w, "result", "worker-a", "judge");
    let ready = open(&w, "next", "judge", "commander");
    grant(&w, "next-work", "judge", &ready, json!(["work"]));

    let first = wake(&w, root, "judge");
    assert_eq!(first["judged"], "ws-result-report", "{first}");
    assert!(
        turns(root)[0]
            .starts_with("You are the judge of one delivered report: report ws-result-report"),
        "{:?}",
        turns(root)
    );
    assert_eq!(first["unjudged"], json!(["ws-result-report"]), "{first}");
    assert_eq!(shown(&w), [format!("unjudged {id}")]);

    w.apply(
        "undecided",
        "judge",
        json!({"operation":"comment","thread":id,"body":"I cannot decide."}),
    );
    let second = wake(&w, root, "judge");
    assert!(
        second["judged"].is_null(),
        "the judge's own words buy no second turn: {second}"
    );
    assert!(turns(root)[1].starts_with("Use the member skill"));
    assert_eq!(shown(&w), [format!("unjudged {id}")]);

    comment(&w, "corrected", &id);
    then(
        root,
        &format!(
            "{} workspace apply {} {} {}/verdict.json",
            env!("CARGO_BIN_EXE_ac"),
            w.endpoint,
            w.credential("judge").display(),
            root.display()
        ),
    );
    std::fs::write(
        root.join("verdict.json"),
        json!({"key":"verdict","command":assess(&w, &id, "ws-result-report", "reject")})
            .to_string(),
    )
    .unwrap();
    let third = wake(&w, root, "judge");
    assert_eq!(
        third["judged"], "ws-result-report",
        "a correction offers it again: {third}"
    );
    assert_eq!(task(&w, &id)["state"]["phase"], "ready");
    assert_eq!(third["unjudged"], json!([]), "{third}");
    assert!(shown(&w).is_empty(), "{:?}", shown(&w));
}

#[test]
fn a_report_is_offered_only_to_its_live_independent_judge() {
    let w = Workspace::new();
    session(&w, "judge");
    session(&w, "other");
    session(&w, "main-1");
    session(&w, "main-2");
    let id = reported(&w, "result", "worker-a", "judge");
    assert_eq!(offered(&w, "judge"), std::slice::from_ref(&id));
    grant(&w, "other-assess", "other", &id, json!(["assess"]));
    assert!(offered(&w, "other").is_empty(), "not the named judge");
    assert!(offered(&w, "worker-a").is_empty());

    let own = reported(&w, "own", "judge", "judge");
    assert!(!offered(&w, "judge").contains(&own), "its own report");

    let source = w.show()["comments"][0]["source"].clone();
    let seat = |key: &str, who: &str| {
        w.apply(key,"commander",json!({"operation":"commission","role":"main","sessions":[who],"scope":{"kind":"company"},"capabilities":["manage","assess"],"source":source,"reason":"Fixture main."}));
        w.apply(&format!("bind-{key}"),who,json!({"operation":"bind","commission":key,"generation":0,"session":who,"reason":"Fixture main.","evidence":[{"reference":"fixture","observation":"Enrolled."}]}));
    };
    let unseat = |key: &str| {
        w.apply(
            &format!("revoke-{key}"),
            "commander",
            json!({"operation":"revoke_commission","commission":key,"reason":"Fixture."}),
        );
    };
    seat("seat-1", "main-1");
    let mains = reported(&w, "mains", "worker-b", "main-1");
    unseat("seat-1");
    assert!(
        offered(&w, "main-1").is_empty(),
        "a former main never judges"
    );
    assert!(!offered(&w, "judge").contains(&mains), "a vacant seat");
    seat("seat-2", "main-2");
    assert!(!offered(&w, "judge").contains(&mains), "another live main");

    w.apply(
        "hold",
        "commander",
        json!({"operation":"hold","thread":id,"seconds":3600,"reason":"Fixture."}),
    );
    assert!(!offered(&w, "judge").contains(&id), "a held conversation");
    w.apply(
        "unhold",
        "commander",
        json!({"operation":"hold","thread":id,"seconds":0,"reason":"Fixture."}),
    );
    w.apply("asked","commander",json!({"operation":"question","thread":id,"basis":w.show()["threads"].as_array().unwrap().iter().find(|t| t["id"] == id).unwrap()["basis"],"body":"Which one?","options":[],"respondent":"commander","supersedes":null,"affects":[],"evidence_html":null,"grounds":null,"images":null,"about":null,"tailscale":null}));
    assert!(!offered(&w, "judge").contains(&id), "an open question");

    let second = reported(&w, "second", "worker-a", "judge");
    assert_eq!(offered(&w, "judge"), std::slice::from_ref(&second));
    let revoke = w.show()["grants"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == "second-assess")
        .map(|g| g["id"].clone())
        .unwrap();
    w.apply(
        "revoke",
        "commander",
        json!({"operation":"revoke","grant":revoke,"reason":"Fixture."}),
    );
    assert!(offered(&w, "judge").is_empty(), "a revoked grant");
}

#[test]
fn a_live_judge_turn_hides_only_its_report_and_a_failing_one_is_retried_three_times() {
    let w = Workspace::new();
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    fixture(root);
    session(&w, "judge");
    session(&w, "member");
    let id = reported(&w, "result", "worker-a", "judge");
    let ready = open(&w, "next", "member", "commander");
    grant(&w, "next-work", "member", &ready, json!(["work"]));
    // Bounded, so a failed assertion leaves no turn waiting for a file that will never appear.
    then(
        root,
        &format!(
            "n=0; while [ ! -e {}/go ] && [ $n -lt 900 ]; do sleep 0.1; n=$((n+1)); done",
            root.display()
        ),
    );
    let judge = start(&w, root, "judge");
    let began = Instant::now();
    while turns(root).is_empty() {
        assert!(began.elapsed() < Duration::from_secs(60), "judge turn");
        std::thread::sleep(Duration::from_millis(50));
    }
    let again = wake(&w, root, "judge");
    assert_eq!(again["act"], "idle", "{again}");
    let member = start(&w, root, "member");
    while turns(root).len() < 2 {
        assert!(
            began.elapsed() < Duration::from_secs(60),
            "a young judge turn holds back no ready work"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    std::fs::write(root.join("go"), "").unwrap();
    answer(judge);
    answer(member);
    std::fs::remove_dir_all(root.join("state-judge")).unwrap();

    then(root, "exit 1");
    let record = |root: &Path| {
        let state = std::fs::read_dir(root.join("state-judge")).ok()?;
        state.map(|entry| entry.unwrap().path()).find(|p| {
            p.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("cron-judge-")
        })
    };
    for attempt in 1..=3 {
        let ran = wake(&w, root, "judge");
        assert_eq!(ran["judged"], "ws-result-report", "{attempt}: {ran}");
        assert_eq!(shown(&w), [format!("unjudged {id}")]);
    }
    let after = wake(&w, root, "judge");
    assert_eq!(after["act"], "idle", "{after}");
    assert_eq!(after["unjudged"], json!(["ws-result-report"]), "{after}");

    let hour_ago = std::time::SystemTime::now() - Duration::from_secs(3601);
    std::fs::File::options()
        .write(true)
        .open(record(root).unwrap())
        .unwrap()
        .set_modified(hour_ago)
        .unwrap();
    let later = reported(&w, "later", "worker-a", "judge");
    let untried = wake(&w, root, "judge");
    assert_eq!(
        untried["judged"], "ws-later-report",
        "a report that keeps failing starves no other: {untried}"
    );
    then(root, "");
    let recovered = wake(&w, root, "judge");
    assert_eq!(recovered["judged"], "ws-result-report", "{recovered}");
    assert_eq!(task(&w, &later)["state"]["phase"], "reported");
}

#[test]
fn a_stopped_task_of_the_judge_comes_before_a_report() {
    let w = Workspace::new();
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    fixture(root);
    session(&w, "judge");
    reported(&w, "result", "worker-a", "judge");
    let own = open(&w, "own", "judge", "commander");
    grant(&w, "own-work", "judge", &own, json!(["work"]));
    take(&w, "own-take", "judge", &own);
    let ran = wake(&w, root, "judge");
    assert!(ran["judged"].is_null(), "{ran}");
    assert!(
        turns(root)[0].contains(&format!("First continue the stopped task {own}")),
        "{:?}",
        turns(root)
    );
}
