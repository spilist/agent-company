use serde_json::Value;
use std::{fs, io, io::Write, path::Path, process::exit};

pub fn run(kind: &str, dir: &Path, args: &[&str]) {
    // Records each call and replays NAME.out, so a test can change a unit's state between calls.
    if let Some(name) = kind.strip_prefix("unit-replay-") {
        let mut log = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(format!("{name}.args")))
            .unwrap();
        writeln!(log, "{}", args.join(" ")).unwrap();
        if args.contains(&"start") && dir.join(format!("{name}.reject")).exists() {
            exit(1);
        }
        if let Ok(out) = fs::read_to_string(dir.join(format!("{name}.out"))) {
            print!("{out}");
        }
        return;
    }
    if kind == "unit-activating" {
        println!("ActiveState=activating");
        return;
    }
    if kind == "unit-delay" {
        if args.is_empty() {
            let status = std::process::Command::new(dir.join("provider"))
                .arg("child")
                .status()
                .unwrap();
            assert!(status.success());
        } else {
            std::thread::sleep(std::time::Duration::from_secs(1));
            fs::write(dir.join("effect"), "x").unwrap();
        }
        return;
    }
    if kind == "unit-retire" {
        return retire(dir, args);
    }
    let pr: Value = serde_json::from_slice(&fs::read(dir.join("pr")).unwrap()).unwrap();
    let branch = pr["head"]["ref"].as_str().unwrap();
    let commit = pr["head"]["sha"].as_str().unwrap();
    let reference = format!("refs/heads/{branch}");
    let pushed = dir.join("pushed");
    let created = dir.join("created");
    match (kind, args) {
        ("unit-git", ["rev-parse", "--show-toplevel"]) => println!("{}", dir.display()),
        ("unit-git", ["remote", "get-url", ..]) => println!("https://github.com/owner/repo.git"),
        ("unit-git", ["rev-parse", "--verify", ..]) => println!("{commit}"),
        ("unit-git", ["ls-remote", "--heads", ..]) => {
            if pushed.exists() {
                println!("{commit}\t{reference}");
            }
        }
        ("unit-git", args) if args.contains(&"push") => {
            assert!(args.contains(&format!("--force-with-lease={reference}:").as_str()));
            writeln!(super::append(&pushed), "push").unwrap();
            exit(1);
        }
        ("unit-gh", args) if args.contains(&"GET") => {
            if created.exists() && dir.join("visible").exists() {
                println!("[{pr}]");
            } else {
                println!("[]");
            }
        }
        ("unit-gh", args) if args.contains(&"POST") => {
            let req: Value = serde_json::from_reader(io::stdin().lock()).unwrap();
            let prompt =
                include_str!("../crates/ac-cli/src/workspace/landing/pr-friction.txt").trim();
            assert!(prompt.contains("docs/Landing.md"), "{prompt}");
            assert_eq!(
                req,
                serde_json::json!({
                    "title":"Integrate report report-1", "head":branch, "base":"main",
                    "body":format!("Automated integration of report report-1 at {commit}.\n\n{prompt}")
                })
            );
            writeln!(super::append(&created), "POST").unwrap();
            exit(1);
        }
        _ => panic!("unexpected {kind} arguments {args:?}"),
    }
}

pub fn retire(dir: &Path, args: &[&str]) {
    let open = || -> Vec<Value> {
        fs::read(dir.join("open"))
            .map_or(Vec::new(), |bytes| serde_json::from_slice(&bytes).unwrap())
    };
    let number = |path: &str| -> u64 { path.rsplit('/').next().unwrap().parse().unwrap() };
    match args {
        [_, _, _, _, "GET", path, "--jq", _] if path.contains("pulls?state=open&base=main&") => {
            writeln!(super::append(&dir.join("listed")), "{path}").unwrap();
            let rows = if path.ends_with("&page=1") {
                open()
            } else {
                Vec::new()
            };
            print!("{}", Value::from(rows));
        }
        [_, _, _, _, "GET", path] => {
            let moved = dir.join("retarget").exists();
            let found = open()
                .into_iter()
                .find(|pr| pr["number"] == number(path))
                .map(|mut pr| {
                    if moved {
                        pr["base"]["ref"] = serde_json::json!("other");
                    }
                    pr
                });
            print!("{}", found.unwrap_or(serde_json::json!({"state":"closed"})));
        }
        [_, _, _, _, "PATCH", path, "--input", "-"] => {
            let request: Value = serde_json::from_reader(io::stdin().lock()).unwrap();
            let sent = serde_json::json!({"path":path,"request":request});
            writeln!(super::append(&dir.join("closed")), "{sent}").unwrap();
            if dir.join("lose").exists() {
                exit(1);
            }
            let rest: Vec<Value> = open()
                .into_iter()
                .filter(|pr| pr["number"] != number(path))
                .collect();
            let staged = dir.join("open.new");
            fs::write(&staged, Value::from(rest).to_string()).unwrap();
            fs::rename(staged, dir.join("open")).unwrap();
            print!(
                "{}",
                serde_json::json!({"number":number(path),"state":"closed"})
            );
        }
        _ => panic!("unexpected retire arguments {args:?}"),
    }
}
