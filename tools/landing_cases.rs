use super::fixture_log::{append, record_request};
use serde_json::json;
use std::{fs, io::Write, path::Path, thread::sleep, time::Duration};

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
        assert!(name != "AC_SETTINGS" || value.ends_with("/builtin-landing"));
        job.env(name, value);
    }
    names.sort_unstable();
    assert_eq!(names, ["AC_SETTINGS", "AC_STORE", "PATH"]);
    writeln!(append(&dir.join("launches")), "{}", args.last().unwrap()).unwrap();
    #[expect(clippy::zombie_processes, reason = "emulate detached systemd launch")]
    job.args(&args[7..])
        .process_group(0)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
}

pub fn arrival(path: &Path, args: &[&str]) {
    let [prompt, head, provider, model] = args else {
        panic!()
    };
    assert!(matches!(*provider, "claude" | "opencode"));
    assert!(!model.is_empty());
    let text = fs::read_to_string(prompt).unwrap();
    assert!(text.contains("Land the change") && text.contains("diff --git"));
    if Path::new("deferred-arrival").exists() {
        writeln!(append(&path.with_file_name("calls")), "{provider}").unwrap();
        let reason = if *provider == "claude" {
            "login_required"
        } else {
            "capacity"
        };
        println!(
            "{}",
            json!({"provider":provider,"head":head,"verdict":"defer",
            "detail":"private-review-sentinel","reason":reason})
        );
        return;
    }
    if Path::new("unusable-arrival").exists() {
        let borrowed =
            json!({"provider":"claude","head":head,"verdict":"pass","detail":"another reviewer"});
        println!(
            "{}",
            if *provider == "claude" {
                "pass".into()
            } else {
                borrowed.to_string()
            }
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
                writeln!(append(&dir.join("polls")), "poll").unwrap();
            }
            let head = query.split("head_sha=").nth(1).unwrap();
            format!("ci-{}", head.split('&').next().unwrap())
        }
        ("POST", ["actions", "runs", run, "cancel"]) => {
            let refused = dir.join("refuse-cancel").exists();
            let log = dir.join(if refused { "refused" } else { "cancelled" });
            writeln!(append(&log), "{run}").unwrap();
            if refused {
                std::process::exit(1);
            }
            print!("{{}}");
            return true;
        }
        ("PUT", ["pulls", _, "merge"]) => {
            let hold = dir.join("builtin-checkout/.git/ac-landing-pending");
            assert!(hold.metadata().unwrap().len() > 0);
            writeln!(append(&dir.join("merges")), "{path}").unwrap();
            record_request(dir, "sent");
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
