//! Landing provider cases exercised through the workspace server clock.
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Write},
    path::Path,
    thread::sleep,
    time::Duration,
};

/// Only dispatch belongs to the launcher's deadline. The unit has its own lifetime.
pub fn launch(dir: &Path, args: &[&str]) {
    use std::os::unix::process::CommandExt;
    let mut job = std::process::Command::new(args[6]);
    let mut names = Vec::new();
    for setting in &args[3..6] {
        let (name, value) = setting
            .strip_prefix("--setenv=")
            .unwrap()
            .split_once('=')
            .unwrap();
        names.push(name);
        job.env(name, value);
    }
    names.sort_unstable();
    assert_eq!(names, ["AC_SETTINGS", "AC_STORE", "PATH"]);
    let store = dir.join("store");
    let launches = dir.join("launches");
    let gate = store.join("serial");
    let previous =
        (gate.is_file() && launches.exists()).then(|| fs::read_to_string(&launches).unwrap());
    // Record attempts before rejecting an overlap. The caller may recover and retry.
    writeln!(super::append(&launches), "{}", args.last().unwrap()).unwrap();
    if let Some(previous) = previous {
        let receipt: Value =
            serde_json::from_slice(&fs::read(store.join("landing-github-installed.json")).unwrap())
                .unwrap();
        assert_eq!(receipt["report"], fs::read_to_string(gate).unwrap());
        assert_eq!(receipt["commit"], previous.trim());
        assert!(!store.join("runtime/upgrade-pending").exists());
    }
    #[expect(clippy::zombie_processes, reason = "emulate detached systemd launch")]
    job.args(&args[7..])
        .process_group(0)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
}

pub fn run(kind: &str, dir: &Path) {
    let r: Value = serde_json::from_reader(io::stdin()).unwrap();
    let op = r["operation"].as_str().unwrap();
    let task = r["work"]["task"].as_str().unwrap();
    let base = "2".repeat(40);
    let (head, merged): (String, String) = if kind == "case-managed" {
        serde_json::from_slice(&fs::read(dir.join("revisions")).unwrap()).unwrap()
    } else {
        ("1".repeat(40), "3".repeat(40))
    };
    let opened = json!({
        "exists":true, "conflict":false, "head":head, "base":base,
        "tested_head":head, "tested_base":base, "tested_merge":merged, "ci":"success"
    });
    let path = dir.join(match kind {
        "case-parallel" => {
            assert!(matches!(task, "ws-request-task" | "ws-next-task"));
            task
        }
        "case-queue" | "case-lost" => "queue-state",
        _ => "landing-state",
    });
    let mut state = if path.exists() {
        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap()
    } else {
        json!({"exists":false,"conflict":false})
    };
    match kind {
        "case-stale" => {
            if op == "observe" {
                let running = fs::File::create(dir.join("observer")).unwrap();
                running.lock().unwrap();
                fs::write(dir.join("observing"), "").unwrap();
                while !dir.join("release").exists() && dir.exists() {
                    sleep(Duration::from_millis(50));
                }
            } else {
                fs::write(dir.join("effect"), "").unwrap();
            }
        }
        "case-cancel" => {
            fs::write(dir.join("seen"), task).unwrap();
            state = opened.clone();
            state["ci"] = json!("pending");
        }
        "case-queue" | "case-lost" => {
            state["mode"] = json!("queue");
            state["queue_policy_verified"] = json!(true);
        }
        "case-install" | "case-managed" | "case-parallel" | "case-unit" => {}
        _ => panic!("unknown landing case {kind}"),
    }
    match op {
        "observe" => {
            println!("{state}");
            return;
        }
        "open" if state["mode"] == "queue" => {
            state["exists"] = json!(true);
            state["head"] = json!(head);
            state["queue_state"] = json!("unqueued");
        }
        "open" => state = opened,
        "rerun" if kind == "case-unit" => write!(super::append(&dir.join("reruns")), "1").unwrap(),
        "enqueue" => {
            assert_eq!(r["expected_head"], head);
            write!(super::append(&dir.join("queue-count")), "1").unwrap();
            if kind == "case-lost" {
                std::process::exit(1);
            }
            state["queue_state"] = json!("merged");
            state["merged_commit"] = json!(merged);
            state["merged_commit_checks_verified"] = json!(true);
        }
        "merge" => {
            if kind == "case-unit" && dir.join("move-base").exists() {
                state["base"] = json!("4".repeat(40));
                fs::write(&path, state.to_string()).unwrap();
            }
            assert_eq!(r["expected_head"], state["head"]);
            assert_eq!(r["expected_base"], state["base"]);
            assert_eq!(r["tested_merge"], state["tested_merge"]);
            assert_eq!(state["ci"], "success");
            state["merged_commit"] = state["tested_merge"].clone();
        }
        "prepare_install" => {
            assert_eq!(kind, "case-managed");
            assert_eq!(r["merged_commit"], state["merged_commit"]);
            state["checkout"] = json!(dir.join("checkout"));
        }
        "install" | "confirm_install" => {
            assert_eq!(op == "confirm_install", kind == "case-managed");
            assert_eq!(r["merged_commit"], state["merged_commit"]);
            if kind == "case-parallel" {
                while !dir.join("install-gate").exists() {
                    sleep(Duration::from_millis(50));
                }
            }
            state["installed_commit"] = state["merged_commit"].clone();
        }
        _ => panic!("unexpected provider operation {op}"),
    }
    fs::write(path, state.to_string()).unwrap();
    if kind == "case-unit" && op == "merge" && dir.join("lose-response").exists() {
        std::process::exit(1);
    }
    if kind == "case-parallel" {
        writeln!(super::append(&dir.join("parallel-log")), "{op} {task}").unwrap();
    }
    println!(r#"{{"ok":true}}"#);
}

pub fn arrival(args: &[&str]) {
    let [prompt, head, provider] = args else {
        panic!()
    };
    assert!(matches!(*provider, "claude" | "pi"));
    let text = fs::read_to_string(prompt).unwrap();
    assert!(text.contains("Land the change") && text.contains("diff --git"));
    if Path::new("defer-arrival").exists() {
        println!(
            "{}",
            json!({"provider":provider,"head":head,"verdict":"defer","detail":"unread scope"})
        );
        return;
    }
    if Path::new("invalid-arrival").exists() {
        println!("pass");
        return;
    }
    if Path::new("self-arrival").exists() {
        println!(
            "{}",
            json!({"provider":"codex","head":head,"verdict":"pass","detail":"same author"})
        );
        return;
    }
    let block = Path::new("reject-arrival").exists();
    if block {
        assert!(Path::new("caller").exists());
        let marker = Path::new(prompt).with_file_name("previous");
        if !marker.exists() {
            fs::write(marker, provider).unwrap();
            std::process::exit(1);
        }
        assert_ne!(fs::read_to_string(marker).unwrap(), *provider);
    }
    println!(
        "{}",
        serde_json::json!({"provider":provider,"head":head,
                "verdict":if block {"block"} else {"pass"},
                "detail":if block {"retry loses the marker"} else {"checked merged caller"}})
    );
}

pub fn gate(dir: &Path, name: &str, request: &str) {
    if !dir.join(name).exists() {
        return;
    }
    let gated = dir.join("gated");
    fs::write(dir.join("gating"), request).unwrap();
    fs::rename(dir.join("gating"), &gated).unwrap();
    while gated.exists() {
        sleep(Duration::from_millis(10));
    }
}

pub fn lane(dir: &Path, method: &str, path: &str) -> bool {
    let lanes = dir.join("lanes");
    let (route, query) = path.split_once('?').unwrap_or((path, ""));
    let parts: Vec<_> = route.split('/').collect();
    let name = match (method, parts.as_slice()) {
        ("GET", ["pulls", number, "reviews" | "comments"]) if !number.is_empty() => {
            print!("[]");
            return true;
        }
        ("GET", ["pulls", number]) => format!("pull-{number}"),
        ("GET", ["pulls", number, "files"]) => format!("files-{number}"),
        ("GET", ["issues", number, "comments"]) => {
            gate(dir, "gate-comments", number);
            format!("comments-{number}")
        }
        ("GET", ["actions", "runs", run, "jobs"]) if lanes.join(format!("jobs-{run}")).exists() => {
            format!("jobs-{run}")
        }
        ("GET", ["actions", "workflows", "verify.yml", "runs"])
            if query.contains("event=pull_request") =>
        {
            if dir.join("count-polls").exists() {
                writeln!(super::append(&dir.join("polls")), "poll").unwrap();
            }
            let head = query.split("head_sha=").nth(1).unwrap();
            format!("ci-{}", head.split('&').next().unwrap())
        }
        ("POST", ["actions", "runs", run, "cancel"]) => {
            let refused = dir.join("refuse-cancel").exists();
            let log = dir.join(if refused { "refused" } else { "cancelled" });
            writeln!(super::append(&log), "{run}").unwrap();
            if refused {
                std::process::exit(1);
            }
            print!("{{}}");
            return true;
        }
        ("PUT", ["pulls", _, "merge"]) => {
            let hold = dir.join("builtin-checkout/.git/ac-landing-pending");
            assert!(hold.metadata().unwrap().len() > 0);
            writeln!(super::append(&dir.join("merges")), "{path}").unwrap();
            super::record_request(dir, "sent");
        }
        _ => return false,
    };
    let text = fs::read_to_string(lanes.join(name));
    print!(
        "{}",
        text.unwrap_or_else(|_| r#"{"workflow_runs":[]}"#.into())
    );
    true
}
