use super::{Overlord, Workspace, pane, until};
use serde_json::{Value, json};
use std::{os::unix::fs::PermissionsExt, path::Path, process::Command};

const TASK: &str = "ws-request-task";
const AGENT: &str = "#!/bin/sh\npwd > seen\nprintf '%s\\n' \"$@\" >> seen\nenv | cut -d= -f1 > seen.env\nn=0\nwhile [ ! -e go ] && [ $n -lt 600 ]; do sleep 0.1; n=$((n+1)); done\nexit 7\n";

fn git(project: &Path, args: &[&str]) {
    let identity = ["-c", "user.name=F", "-c", "user.email=f@example.test"];
    let mut git = Command::new("git");
    git.arg("-C").arg(project).args(identity).args(args);
    assert!(git.status().unwrap().success());
}

fn worker(w: &Workspace, tmux_pane: &str, args: &[&str]) -> Command {
    let root = w.directory.path();
    let path = std::env::var("PATH").unwrap();
    let overlord = std::fs::read_to_string(root.join("overlord")).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command.arg("worker").args(args);
    command.current_dir(root.join("project"));
    command.env("AC_SLOTS", root.join("slots"));
    command
        .env("AC_SLOT_COUNT", "5")
        .env("TMUX_PANE", tmux_pane);
    command
        .env("AC_OVERLORD", overlord)
        .env("AC_SECRET", "hidden");
    command.env("PATH", format!("{}:{path}", root.join("bin").display()));
    command
}

fn start(w: &Workspace, name: &str) -> Option<i32> {
    let store = w.store.to_str().unwrap();
    let args = ["start", store, &w.endpoint, name, TASK, "codex", "%1"];
    worker(w, "", &args).output().unwrap().status.code()
}

fn pass(w: &Workspace) -> Value {
    let store = w.store.to_str().unwrap();
    let args = ["pass", store, &w.endpoint, "w5"];
    let output = worker(w, "", &args).output().unwrap();
    let standing: Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
    let fine = !standing.is_null() && standing["act"] != "look";
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code() == Some(0), fine, "{said}");
    standing["standing"].clone()
}

#[test]
fn a_worker_is_recorded_before_its_window_entered_once_in_its_pane_and_followed_to_its_release() {
    let mut w = Workspace::empty();
    let stand = Overlord::start(&w, vec![]);
    w.start();
    let root = std::fs::canonicalize(w.directory.path()).unwrap();
    let (project, bin) = (root.join("project"), root.join("bin"));
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    git(&project, &["init", "--quiet"]);
    let first = ["commit", "--quiet", "--allow-empty", "--message", "First"];
    git(&project, &first);
    std::fs::write(bin.join("codex"), AGENT).unwrap();
    std::fs::set_permissions(bin.join("codex"), PermissionsExt::from_mode(0o755)).unwrap();
    w.apply("request", "commander", json!({"operation":"open","title":"Note","body":"Write a note","requirements":"A note exists.","consumer":"commander"}));
    w.apply("other", "commander", json!({"operation":"discuss","target":{"kind":"task","id":TASK},"body":"Another discussion", "session":null}));
    let slot = |n: u8| format!("{}/slots/{n}", root.display());
    let listed =
        |agent: &str, state: &str, facts: Value| pane("%5", agent, "thread-9", state, facts);
    let shell = |cwd: &str, more: Value| {
        let mut facts = json!({"session_id":null,"pid":77,"started":5,"cwd":cwd});
        for (key, value) in more.as_object().into_iter().flatten() {
            facts[key] = value.clone();
        }
        listed("shell", "running", facts)
    };

    let invalid = [
        "start",
        w.store.to_str().unwrap(),
        &w.endpoint,
        "bad-agent",
        TASK,
        "not-an-agent",
        "%1",
    ];
    assert_eq!(
        worker(&w, "", &invalid).output().unwrap().status.code(),
        Some(2)
    );
    let args = [
        "start",
        w.store.to_str().unwrap(),
        &w.endpoint,
        "bad-window",
        TASK,
        "codex",
        "bad",
    ];
    assert_eq!(
        worker(&w, "", &args).output().unwrap().status.code(),
        Some(2)
    );

    let unfit = [
        vec![shell(&slot(1), json!({"pane":"%6"}))],
        vec![shell("/elsewhere", json!({}))],
        vec![shell(&slot(3), json!({"agent":"codex"}))],
        vec![shell(&slot(4), json!({"started":null}))],
    ];
    for (name, panes) in ["w1", "w2", "w3", "w4"].into_iter().zip(unfit) {
        stand.set(panes);
        assert_eq!(start(&w, name), Some(2));
    }
    let asked = &stand.posts(201)[0];
    let record: Value = serde_json::from_str(asked["record"].as_str().unwrap()).unwrap();
    let request = record["request"].as_str().unwrap();
    let create = json!({"request_id":request,"kind":"window","target":"%1","cwd":slot(1)});
    assert_eq!(asked["sent"], create);
    assert_eq!(
        record,
        json!({"task":TASK,"agent":"codex","request":request})
    );
    assert_eq!(
        stand.posts(200).len(),
        0,
        "nothing is typed into an unfit pane"
    );

    let (home, files) = (slot(5), format!("{}/tree/.worker", slot(5)));
    stand.set(vec![shell(&home, json!({}))]);
    assert_eq!(start(&w, "w5"), Some(0));
    let line = stand.post(200, 0);
    let entering = format!("{} worker enter w5", env!("CARGO_BIN_EXE_ac"));
    assert_eq!(
        line,
        json!({"pane":"%5","text":entering,"submit":true,"id":line["id"]})
    );
    let prompt = std::fs::read_to_string(format!("{files}/prompt.txt")).unwrap();
    assert!(!prompt.contains("commander.key") && prompt.contains("credentials/w5.key"));
    assert_eq!(
        worker(&w, "%9", &["enter", "w5"]).status().unwrap().code(),
        Some(2)
    );
    assert!(
        !Path::new(&files).join("entered").exists(),
        "another pane enters nothing"
    );
    let mut entered = worker(&w, "%5", &["enter", "w5"]).spawn().unwrap();
    let child = until("the agent mark", || {
        std::fs::read_to_string(format!("{files}/agent"))
            .ok()?
            .parse::<u64>()
            .ok()
    });
    let agent = |state: &str, more: Value| {
        let mut facts = json!({"pid":child,"started":6,"cwd":home,"task":{"finished_at":9}});
        for (key, value) in more.as_object().into_iter().flatten() {
            facts[key] = value.clone();
        }
        listed("codex", state, facts)
    };
    let stands = |panes: Vec<Value>, standing: &str| {
        stand.set(panes);
        assert_eq!(pass(&w), standing);
    };

    stands(vec![agent("working", json!({"pane":"%6"}))], "vanished");
    stands(vec![agent("working", json!({"pid":child + 1}))], "vanished");
    stands(vec![shell(&home, json!({"pid":78}))], "vanished");
    stands(vec![shell(&home, json!({"started":4}))], "vanished");
    stands(
        vec![agent("working", json!({"cwd":"/elsewhere"}))],
        "foreign",
    );
    stands(vec![agent("idle", json!({"agent":"shell"}))], "unseen");
    stands(
        vec![agent("working", json!({"state_approx":true}))],
        "unseen",
    );
    assert_eq!(
        w.show()["sessions"],
        json!([]),
        "only an exact session id registers"
    );
    stands(vec![agent("working", json!({}))], "seen");
    let view = w.show();
    assert_eq!(view["sessions"][0]["provider_session"], "thread-9");
    let scope = json!({"kind":"target","key":format!("task:{TASK}")});
    assert_eq!(view["grants"][0]["scope"], scope);
    assert_eq!(view["grants"][0]["capabilities"], json!(["work"]));
    assert_eq!(view["grants"][0]["issuer"], "controller");
    let task_thread = view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == TASK)
        .unwrap();
    assert_eq!(task_thread["session"], "w5");

    w.apply(
        "take",
        "w5",
        json!({"operation":"take","task":TASK,"expected":w.basis()}),
    );
    stands(vec![agent("idle", json!({}))], "stalled");
    w.apply("report", "w5", json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":"ws-take","summary":"Done.","evidence":[{"reference":"fixture","observation":"Seen."}]}));
    stands(vec![agent("working", json!({}))], "finishing");
    stands(
        vec![agent("idle", json!({"pending_questions":1}))],
        "finishing",
    );
    stands(
        vec![agent("idle", json!({"task":{"finished_at":null}}))],
        "finishing",
    );
    stands(
        vec![agent("idle", json!({"state_approx":true}))],
        "finishing",
    );
    stands(vec![agent("idle", json!({"cwd":"/elsewhere"}))], "foreign");
    assert_eq!(
        stand.posts(200).len(),
        1,
        "no exit is typed to an unfit pane"
    );
    stand.answers(Some((409, "busy")));
    stands(vec![agent("idle", json!({}))], "finished");
    assert!(
        !Path::new(&files).join("exit").exists(),
        "a refused exit leaves no mark"
    );
    stand.answers(None);
    stands(vec![agent("idle", json!({}))], "finished");
    let id = format!("{}-exit", line["id"].as_str().unwrap());
    let exit = json!({"pane":"%5","text":"/exit","submit":true,"id":id,"expect_session_id":"thread-9","expect_idle":true});
    assert_eq!(stand.post(200, 1), exit);

    std::fs::write(format!("{home}/go"), "").unwrap();
    assert!(entered.wait().unwrap().success());
    assert_eq!(
        worker(&w, "%5", &["enter", "w5"]).status().unwrap().code(),
        Some(2)
    );
    assert_eq!(
        std::fs::read_to_string(format!("{files}/status")).unwrap(),
        "7"
    );
    let seen = std::fs::read_to_string(format!("{home}/seen")).unwrap();
    let free = "--dangerously-bypass-approvals-and-sandbox\n";
    assert!(
        seen.starts_with(&format!("{home}\n")) && seen.contains(free),
        "{seen}"
    );
    let names = std::fs::read_to_string(format!("{home}/seen.env")).unwrap();
    assert!(
        names.contains("TMUX_PANE\n") && !names.contains("AC_"),
        "{names}"
    );

    std::fs::write(format!("{home}/tree/left.txt"), "").unwrap();
    stands(vec![agent("idle", json!({}))], "left_work");
    stand.set(vec![shell(&home, json!({}))]);
    stand.then(vec![]);
    assert_eq!(
        pass(&w),
        Value::Null,
        "a pane that changed before the close is not closed"
    );
    assert_eq!(stand.posts(200).len(), 2);
    stands(vec![shell(&home, json!({}))], "ended");
    let close = [
        json!({"pane":"%5","key":"C-b"}),
        json!({"pane":"%5","text":"x"}),
    ];
    assert_eq!(stand.posts(200)[2..], close);
    stands(vec![], "left_work");
    std::fs::remove_file(format!("{home}/tree/left.txt")).unwrap();
    stands(vec![], "released");
    assert!(w.show()["grants"][0]["revoked_at"].is_string());
    assert!(!w.credential("w5").exists() && !Path::new(&files).exists());
    assert_eq!(
        start(&w, "w5"),
        Some(2),
        "a registered name cannot be reused"
    );
    let args = [
        "start",
        w.store.to_str().unwrap(),
        &w.endpoint,
        "uncertain",
        TASK,
        "codex",
        "uncertain",
    ];
    let output = worker(&w, "", &args).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("uncertain; slot remains held"));
    assert!(Path::new(&files).join("worker.json").exists());
}
