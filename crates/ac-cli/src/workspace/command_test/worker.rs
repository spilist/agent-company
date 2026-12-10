use super::{Overlord, Workspace, pane, until};
use serde_json::{Value, json};
use std::{
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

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
    command.env("AC_REPOSITORIES", root.join("worker-repositories.json"));
    let hosted = root.join("worker-repositories.json");
    if !hosted.exists() {
        std::fs::write(&hosted, json!({"ac": root.join("project")}).to_string()).unwrap();
    }
    command
        .env("AC_SLOT_COUNT", "5")
        .env("TMUX_PANE", tmux_pane);
    command
        .env("AC_OVERLORD", overlord)
        .env("AC_SECRET", "hidden");
    command.env("PATH", format!("{}:{path}", root.join("bin").display()));
    command
}

const STARTER: &str = "z-main";

fn begin(w: &Workspace, name: &str, agent: &str, target: &str) -> Command {
    let (store, key) = (w.store.to_str().unwrap(), w.credential(STARTER));
    let key = key.to_str().unwrap();
    let args = ["start", store, &w.endpoint, key, name, TASK, agent, target];
    worker(w, "", &args)
}

fn start(w: &Workspace, name: &str) -> Option<i32> {
    begin(w, name, "codex", "%1")
        .output()
        .unwrap()
        .status
        .code()
}

fn refused(mut start: Command, says: &str) {
    let output = start.output().unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.code() == Some(2) && said.contains(says),
        "{said}"
    );
}

fn pass(w: &Workspace) -> Value {
    let (store, key) = (w.store.to_str().unwrap(), w.credential(STARTER));
    let args = ["pass", store, &w.endpoint, key.to_str().unwrap(), "w5"];
    let output = worker(w, "", &args).output().unwrap();
    let standing: Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
    let fine = !standing.is_null() && standing["act"] != "look";
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code() == Some(0), fine, "{said}");
    standing["standing"].clone()
}

fn register_starter(w: &Workspace) {
    w.apply("starter", "commander", json!({"operation":"register","session":STARTER,"engine":"claude","provider_session":"main","label":STARTER}));
    let keyed = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "key", w.store.to_str().unwrap(), STARTER])
        .output();
    assert!(keyed.unwrap().status.success());
}

fn fixture() -> (Workspace, Overlord, PathBuf) {
    let mut w = Workspace::empty();
    let stand = Overlord::start(&w, vec![]);
    w.start();
    let root = std::fs::canonicalize(w.directory.path()).unwrap();
    (w, stand, root)
}

#[test]
fn a_worker_is_recorded_before_its_window_entered_once_in_its_pane_and_followed_to_its_release() {
    let (w, stand, root) = fixture();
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
    register_starter(&w);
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

    refused(
        begin(&w, "bad-agent", "not-an-agent", "%1"),
        "not a known agent",
    );
    refused(begin(&w, "no-muse", "muse", "%1"), "no slot was claimed");
    assert!(
        !root.join("slots/1/tree").exists(),
        "preflight must precede slot claim"
    );
    refused(
        begin(&w, "bad-window", "codex", "bad"),
        "No window was created",
    );
    for key in ["commander", "administration"] {
        let (store, key) = (w.store.to_str().unwrap(), w.credential(key));
        let key = key.to_str().unwrap();
        let args = [
            "start",
            store,
            &w.endpoint,
            key,
            "bad-key",
            TASK,
            "codex",
            "%1",
        ];
        refused(worker(&w, "", &args), "KEY is the credential file");
    }
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let closed = format!("http://{}", port.local_addr().unwrap());
    drop(port);
    let mut unheard = begin(&w, "unheard", "codex", "%1");
    unheard.env("AC_OVERLORD", closed);
    refused(unheard, "nothing listens");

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
    let lost = begin(&w, "w5", "codex", "lost").output().unwrap();
    assert!(lost.status.success(), "a create asked again names its pane");
    let line = stand.post(200, 0);
    let entering = format!("{} worker enter w5", env!("CARGO_BIN_EXE_ac"));
    assert_eq!(
        line,
        json!({"pane":"%5","text":entering,"submit":true,"id":line["id"]})
    );
    let typed = || {
        let own = |post: &Value| {
            let id = post["id"].as_str();
            id.is_none_or(|id| id.starts_with(line["id"].as_str().unwrap()))
        };
        let (typed, served): (Vec<_>, Vec<_>) = stand.posts(200).into_iter().partition(own);
        let delivery = json!({"pane":"%5","expect_session_id":"thread-9","expect_idle":true});
        for mut post in served {
            let words = post["text"].take();
            assert!(words.as_str().unwrap().contains("Write a note"), "{words}");
            post.as_object_mut()
                .unwrap()
                .retain(|key, _| delivery.get(key).is_some());
            assert_eq!(
                post, delivery,
                "the server types only the task to its worker"
            );
        }
        typed
    };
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
        w.show()["sessions"].as_array().unwrap().len(),
        1,
        "only an exact session id registers"
    );
    stand.set(vec![agent("working", json!({}))]);
    assert_eq!(
        pass(&w),
        Value::Null,
        "a starter without manage assigns nothing"
    );
    let view = w.show();
    assert_eq!(view["grants"][0]["id"], "w5-grant");
    assert!(
        !w.credential("w5").exists() && view["threads"][0]["session"].is_null(),
        "the credential waits for the assignment"
    );
    let source = view["comments"][0]["source"].clone();
    w.apply("z-manage", "commander", json!({"operation":"grant","session":STARTER,"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"The starter manages this task"}));
    w.apply("main-commission", "commander", json!({"operation":"commission","role":"main","sessions":[STARTER],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":view["comments"][0]["source"],"reason":"Main owns returned conversations"}));
    w.apply("main-bind", STARTER, json!({"operation":"bind","commission":"main-commission","generation":0,"session":STARTER,"reason":"Main is active","evidence":[{"reference":"fixture","observation":"Main is registered"}]}));
    let route = |key: &str, to: Value| {
        let thread = w.show()["threads"][0].clone();
        w.apply(key, "commander", json!({"operation":"assign","thread":TASK,"generation":thread["generation"],"expected":thread["basis"]["task"]["expected"],"session":to,"reason":"Fixture"}));
    };
    super::worker_alert::check(&w, &files, &stand, &agent, &stands);
    route("theirs", json!(STARTER));
    let take = json!({"operation":"take","task":TASK,"expected":w.basis()});
    w.apply("theirs-take", STARTER, take);
    let working = pass(&w);
    assert_eq!(working, Value::Null, "a working session keeps its task");
    route("free", Value::Null);
    stands(vec![agent("working", json!({}))], "seen");
    std::fs::remove_file(w.credential("w5")).unwrap();
    stands(vec![agent("working", json!({}))], "seen");
    assert!(
        w.credential("w5").exists(),
        "a lost credential is written again"
    );
    let view = w.show();
    assert_eq!(view["sessions"][0]["provider_session"], "thread-9");
    let scope = json!({"kind":"target","key":format!("task:{TASK}")});
    assert_eq!(view["grants"][0]["scope"], scope);
    assert_eq!(view["grants"][0]["capabilities"], json!(["work"]));
    assert_eq!(view["grants"][0]["issuer"], "administration");
    assert_eq!(view["grants"][0]["acting"], STARTER);
    assert_eq!(view["threads"][0]["id"], TASK);
    assert_eq!(view["threads"][0]["session"], "w5");
    let recorded = view["journal"].to_string();
    assert!(recorded.contains(STARTER) && !recorded.contains("administration"));

    w.apply(
        "take",
        "w5",
        json!({"operation":"take","task":TASK,"expected":w.basis()}),
    );
    stands(vec![agent("idle", json!({}))], "stalled");
    refused(
        begin(&w, "w6", "codex", "%1"),
        "session \"w5\" is working task",
    );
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
    assert_eq!(typed().len(), 1, "no exit is typed to an unfit pane");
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
    assert_eq!(typed()[1], exit);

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
    assert_eq!(typed().len(), 2);
    stands(vec![shell(&home, json!({}))], "ended");
    let close = [
        json!({"pane":"%5","key":"C-b"}),
        json!({"pane":"%5","text":"x"}),
    ];
    assert_eq!(typed()[2..], close);
    stands(vec![], "left_work");
    std::fs::remove_file(format!("{home}/tree/left.txt")).unwrap();
    let before_release = w.show()["journal"]["tasks"][0].clone();
    stands(vec![], "released");
    let released = w.show();
    assert_eq!(released["threads"][0]["session"], STARTER);
    assert_eq!(released["threads"][0]["route_role"], "main");
    assert_eq!(
        released["journal"]["tasks"][0], before_release,
        "returning a conversation preserves its report and revision"
    );
    assert!(w.show()["grants"][0]["revoked_at"].is_string());
    assert!(!w.credential("w5").exists() && !Path::new(&files).exists());
    refused(begin(&w, "w5", "codex", "%1"), "already registered");
    refused(begin(&w, "w7", "codex", "uncertain"), "the slot stays held");
    refused(begin(&w, "w7", "codex", "%1"), "already holds a slot");
}

#[test]
fn a_task_of_another_repository_starts_its_worker_in_that_checkout_from_any_directory() {
    let mut w = Workspace::empty();
    let stand = Overlord::start(&w, vec![]);
    w.start();
    let root = std::fs::canonicalize(w.directory.path()).unwrap();
    let (project, elsewhere, bin) = (
        root.join("project"),
        root.join("elsewhere"),
        root.join("bin"),
    );
    for folder in [&project, &elsewhere, &bin] {
        std::fs::create_dir_all(folder).unwrap();
    }
    for folder in [&project, &elsewhere] {
        git(folder, &["init", "--quiet"]);
        git(
            folder,
            &["commit", "--quiet", "--allow-empty", "--message", "First"],
        );
    }
    std::fs::write(bin.join("codex"), AGENT).unwrap();
    std::fs::set_permissions(bin.join("codex"), PermissionsExt::from_mode(0o755)).unwrap();
    w.apply(
        "repository",
        "commander",
        json!({"operation":"repository","slug":"overlord","remote":null,"reason":"Fixture"}),
    );
    let refused_open = w.command("unknown", "commander", json!({"operation":"open","title":"Note","body":"Write a note","requirements":"A note exists.","consumer":"commander","repository":"nowhere"})).output().unwrap();
    assert!(
        String::from_utf8_lossy(&refused_open.stderr)
            .contains("Repository nowhere is not registered")
    );
    w.apply("request", "commander", json!({"operation":"open","title":"Note","body":"Write a note","requirements":"A note exists.","consumer":"commander","repository":"overlord"}));
    register_starter(&w);
    let view = w.show();
    assert_eq!(view["goals"][0]["repository"], "overlord");
    assert_eq!(view["goals"][0]["work"][0]["repository"], "overlord");
    // The machine maps overlord to a checkout, and the worker is started from the other repository.
    let hosted = root.join("worker-repositories.json");
    std::fs::write(
        &hosted,
        json!({"ac": project, "overlord": elsewhere}).to_string(),
    )
    .unwrap();
    let slot = format!("{}/slots/1", root.display());
    stand.set(vec![pane(
        "%5",
        "shell",
        "thread-9",
        "running",
        json!({"session_id":null,"pid":77,"started":5,"cwd":slot}),
    )]);
    let started = begin(&w, "w1", "codex", "lost").output().unwrap();
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    let common = |tree: &Path| {
        let output = Command::new("git")
            .arg("-C")
            .arg(tree)
            .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
            .output()
            .unwrap();
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    };
    assert_eq!(
        common(&Path::new(&slot).join("tree")),
        format!("{}/.git", elsewhere.display())
    );
    let prompt = std::fs::read_to_string(format!("{slot}/tree/.worker/prompt.txt")).unwrap();
    assert!(prompt.contains(TASK), "{prompt}");
    // A machine that does not map the repository starts nothing.
    std::fs::write(&hosted, json!({"ac": project}).to_string()).unwrap();
    refused(
        begin(&w, "w2", "codex", "lost"),
        "no checkout for repository overlord",
    );
}

#[test]
fn an_opencode_worker_is_started_followed_and_closed() {
    let (w, stand, root) = fixture();
    let (project, bin) = (root.join("project"), root.join("bin"));
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    git(&project, &["init", "--quiet"]);
    git(
        &project,
        &["commit", "--quiet", "--allow-empty", "--message", "First"],
    );
    // A fake opencode: it records where it ran and what it was asked, then waits for `go`.
    std::fs::write(bin.join("opencode"), AGENT).unwrap();
    std::fs::set_permissions(bin.join("opencode"), PermissionsExt::from_mode(0o755)).unwrap();
    w.apply("request", "commander", json!({"operation":"open","title":"Note","body":"Write a note","requirements":"A note exists.","consumer":"commander"}));
    register_starter(&w);
    let slot = |n: u8| format!("{}/slots/{n}", root.display());
    let home = slot(1);
    let tree = format!("{home}/tree");
    let files = format!("{tree}/.worker");
    let shell = |cwd: &str, more: Value| {
        let mut facts = json!({"session_id":null,"pid":77,"started":5,"cwd":cwd});
        for (key, value) in more.as_object().into_iter().flatten() {
            facts[key] = value.clone();
        }
        pane("%5", "shell", "thread-9", "running", facts)
    };
    stand.set(vec![shell(&tree, json!({}))]);
    refused(
        begin(&w, "no-opencode", "opencode", "%1"),
        "no slot was claimed",
    );
    assert!(
        !root.join("slots/1/tree").exists(),
        "preflight must precede slot claim"
    );
    stand.extensions(vec![json!({"id":"opencode","kind":"agent","builtin":false,"enabled":true,"missing_requires":[]})]);
    let started = begin(&w, "w5", "opencode", "%1").output().unwrap();
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    let record: Value =
        serde_json::from_str(stand.posts(201)[0]["record"].as_str().unwrap()).unwrap();
    assert_eq!(record["agent"], json!("opencode"));
    let prompt = std::fs::read_to_string(format!("{files}/prompt.txt")).unwrap();
    assert!(!prompt.contains("commander.key") && prompt.contains("credentials/w5.key"));
    assert_eq!(
        worker(&w, "%9", &["enter", "w5"]).status().unwrap().code(),
        Some(2)
    );
    let mut entered = worker(&w, "%5", &["enter", "w5"]).spawn().unwrap();
    let child = until("the agent mark", || {
        std::fs::read_to_string(format!("{files}/agent"))
            .ok()?
            .parse::<u64>()
            .ok()
    });
    let agent = |state: &str, more: Value| {
        let mut facts = json!({"pid":child,"started":6,"cwd":tree,"task":{"finished_at":9}});
        for (key, value) in more.as_object().into_iter().flatten() {
            facts[key] = value.clone();
        }
        pane("%5", "opencode", "thread-9", state, facts)
    };
    let stands = |panes: Vec<Value>, standing: &str| {
        stand.set(panes);
        assert_eq!(pass(&w), standing);
    };
    let view = w.show();
    let source = view["comments"][0]["source"].clone();
    w.apply("z-manage", "commander", json!({"operation":"grant","session":STARTER,"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"The starter manages this task"}));
    w.apply("main-commission", "commander", json!({"operation":"commission","role":"main","sessions":[STARTER],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":view["comments"][0]["source"],"reason":"Main owns returned conversations"}));
    w.apply("main-bind", STARTER, json!({"operation":"bind","commission":"main-commission","generation":0,"session":STARTER,"reason":"Main is active","evidence":[{"reference":"fixture","observation":"Main is registered"}]}));
    let thread = w.show()["threads"][0].clone();
    w.apply("main-route", "commander", json!({"operation":"assign","thread":thread["id"],"generation":thread["generation"],"expected":thread["basis"]["task"]["expected"],"session":STARTER,"reason":"Fixture"}));
    stands(vec![agent("working", json!({}))], "seen");
    let view = w.show();
    let w5 = view["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == "w5")
        .unwrap();
    assert_eq!(w5["provider_session"], "thread-9");
    assert_eq!(w5["engine"], "opencode");
    let scope = json!({"kind":"target","key":format!("task:{TASK}")});
    assert_eq!(view["grants"][0]["scope"], scope);
    assert_eq!(view["threads"][0]["session"], "w5");
    w.apply(
        "take",
        "w5",
        json!({"operation":"take","task":TASK,"expected":w.basis()}),
    );
    stands(vec![agent("idle", json!({}))], "stalled");
    w.apply("report", "w5", json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":"ws-take","summary":"Done.","evidence":[{"reference":"fixture","observation":"Seen."}]}));
    stands(vec![agent("working", json!({}))], "finishing");
    stands(vec![agent("idle", json!({}))], "finished");
    let exit = stand
        .posts(200)
        .into_iter()
        .find(|post| post["text"].as_str() == Some("exit"))
        .unwrap();
    assert_eq!(exit["pane"], json!("%5"));
    assert_eq!(exit["expect_session_id"], json!("thread-9"));
    assert_eq!(exit["expect_idle"], json!(true));
    std::fs::write(format!("{tree}/go"), "").unwrap();
    assert!(entered.wait().unwrap().success());
    assert_eq!(
        std::fs::read_to_string(format!("{files}/status")).unwrap(),
        "7"
    );
    let seen = std::fs::read_to_string(format!("{tree}/seen")).unwrap();
    assert!(
        seen.starts_with(&format!("{tree}\n")) && seen.contains("--auto\n--prompt\n"),
        "{seen}"
    );
    std::fs::remove_file(format!("{tree}/seen")).unwrap();
    std::fs::remove_file(format!("{tree}/seen.env")).unwrap();
    std::fs::remove_file(format!("{tree}/go")).unwrap();
    std::fs::write(format!("{tree}/left.txt"), "").unwrap();
    stands(vec![agent("idle", json!({}))], "left_work");
    stand.set(vec![shell(&tree, json!({}))]);
    stands(vec![shell(&tree, json!({}))], "ended");
    stands(vec![], "left_work");
    std::fs::remove_file(format!("{tree}/left.txt")).unwrap();
    stands(vec![], "released");
    let released = w.show();
    assert_eq!(released["threads"][0]["session"], STARTER);
    assert!(released["grants"][0]["revoked_at"].is_string());
    assert!(!w.credential("w5").exists() && !Path::new(&files).exists());
}

#[path = "worker_resume_test.rs"]
mod worker_resume_test;
