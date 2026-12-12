//! Process doubles for the landing and upgrade tests. Each test owns its links and state.
use std::{
    env, fs,
    io::{self, Write},
    path::Path,
    process::exit,
};

fn append(path: &Path) -> fs::File {
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap()
}

fn github(dir: &Path, args: &[&str]) {
    let [
        "api",
        "--hostname",
        "github.com",
        "--method",
        method,
        url,
        rest @ ..,
    ] = args
    else {
        panic!("unexpected gh arguments {args:?}");
    };
    let path = url.strip_prefix("repos/spilist/agent-company/").unwrap();
    let key = match (*method, path, rest) {
        ("GET", "pulls/7", []) => {
            if dir.join("sent").exists() {
                "merged"
            } else {
                "pr"
            }
        }
        ("GET", "git/commits/3333333333333333333333333333333333333333", []) => "commit",
        (
            "GET",
            "pulls/7/files?per_page=100&page=1",
            ["--jq", "map({filename, previous_filename})"],
        ) => "files",
        ("GET", "issues/7/comments?per_page=100&page=1", []) => {
            if dir.join("moved").is_file() {
                fs::copy(dir.join("moved"), dir.join("pr")).unwrap();
            }
            "comments"
        }
        (
            "GET",
            "actions/workflows/verify.yml/runs?event=pull_request&head_sha=1111111111111111111111111111111111111111&per_page=1",
            [],
        ) => "ci",
        ("GET", "actions/workflows/verify.yml/runs?event=push&branch=main&per_page=1", []) => {
            "main"
        }
        ("GET", "actions/runs/9/jobs?per_page=100", []) => "jobs",
        ("GET", "actions/runs/8/jobs?per_page=100", []) => "push",
        ("PUT", "pulls/7/merge", ["--input", "-"]) => {
            assert!(dir.join("hold").metadata().unwrap().len() > 0);
            io::copy(&mut io::stdin(), &mut append(&dir.join("sent"))).unwrap();
            exit(1);
        }
        _ => panic!("unexpected gh request {args:?}"),
    };
    print!("{}", fs::read_to_string(dir.join(key)).unwrap());
}

fn systemctl(dir: &Path, args: &[&str]) {
    let log = dir.join("systemctl.log");
    writeln!(append(&log), "{}", args.join(" ")).unwrap();
    let mode = fs::read_to_string(dir.join("units")).unwrap();
    let controller = "agent-company-workspace.service";
    let watcher = concat!("agent-company-watch@", "a.service");
    let expected = if mode == "controller" {
        &[controller][..]
    } else {
        &[controller, watcher][..]
    };
    match args {
        [
            "--user",
            "list-units",
            "--plain",
            "--no-legend",
            "--state=active",
            "agent-company-*",
        ] => match mode.as_str() {
            "empty" => (),
            "watcher" => println!("{watcher}"),
            "controller" => println!("{controller}"),
            "both" | "alternating" => {
                println!("{controller} loaded active running x\n{watcher} loaded active running y")
            }
            _ => panic!("unknown service fixture"),
        },
        ["--user", "is-active", "--quiet", unit] if expected.contains(unit) => {
            let first = fs::read_to_string(log)
                .unwrap()
                .matches("is-active --quiet agent-company-watch")
                .count()
                == 1;
            if mode == "alternating" {
                let checked = dir.join("checked");
                if *unit == controller && checked.exists() || *unit == watcher && !checked.exists()
                {
                    fs::write(checked, "").unwrap();
                    exit(3);
                }
            } else if dir.join("down").exists() || *unit == watcher && first {
                exit(3);
            }
        }
        ["--user", "stop" | "start", units @ ..] if units == expected => (),
        _ => panic!("unexpected systemctl arguments {args:?}"),
    }
}

fn build(program: &str, args: &[&str]) {
    let store = env::var_os("AC_STORE").unwrap();
    let store = Path::new(&store);
    let outcome = env::var("OUTCOME").unwrap_or_default();
    match (program, args) {
        (
            "rustc",
            [
                "--edition=2024",
                "-Dwarnings",
                "-O",
                "tools/prepare.rs",
                "-o",
                "target/prepare",
            ],
        ) => {
            if outcome == "compiler" {
                exit(1);
            }
            fs::copy(env::var_os("PREPARE").unwrap(), "target/prepare").unwrap();
        }
        (
            "submake",
            ["-B", "bootstrap-tools"]
            | ["bootstrap-tools" | "doctor" | "formal" | "context-hook-build" | "web-bootstrap"],
        ) => {
            writeln!(append(&store.join("calls")), "{}", args.join(" ")).unwrap();
            if args == ["-B", "bootstrap-tools"] {
                fs::write(".tools/ready", "").unwrap();
            }
        }
        ("cargo", ["build", "--release", "--locked", "-p", "ac-cli"]) => {
            assert!(Path::new(".tools/ready").is_file())
        }
        ("git", ["rev-parse", "--path-format=absolute", "--git-common-dir"]) => {
            println!("{}", store.parent().unwrap().join("primary/.git").display())
        }
        (
            "npm",
            [
                "exec",
                "--yes",
                "--package=npm@12",
                "--",
                "npm",
                "--prefix",
                ".tools/upgrade-stage/web",
                action @ ..,
            ],
        ) => {
            assert!(Path::new(".tools/ready").is_file());
            let web = Path::new(".tools/upgrade-stage/web");
            let lock = fs::read(web.join("package-lock.json")).unwrap();
            assert_eq!(lock, b"new");
            let installed = web.join("node_modules/installed");
            match action {
                ["ci", "--ignore-scripts"] => {
                    if outcome == "dependency" {
                        exit(1);
                    }
                    fs::create_dir(web.join("node_modules")).unwrap();
                    fs::write(installed, lock).unwrap();
                }
                ["run", "workspace"] => {
                    assert_eq!(lock, fs::read(installed).unwrap());
                    assert!(web.join("../vendor/overlord/web/data").is_file());
                    fs::create_dir_all(web.join("dist/workspace")).unwrap();
                }
                _ => panic!("unexpected npm action {args:?}"),
            }
        }
        ("ac", ["workspace", "upgrade", target, _, assets, rev]) => {
            assert_eq!(store, Path::new(target));
            assert!(Path::new(assets).is_dir());
            let current = store.join("runtime/current");
            fs::create_dir_all(&current).unwrap();
            fs::write(
                current.join("revision"),
                if outcome == "wrong" { "wrong" } else { rev },
            )
            .unwrap();
            if outcome == "error" {
                exit(7);
            }
        }
        _ => panic!("unexpected {program} arguments {args:?}"),
    }
}

fn main() {
    let argv: Vec<_> = env::args().collect();
    let path = Path::new(&argv[0]);
    let args: Vec<_> = argv[1..].iter().map(String::as_str).collect();
    match path.file_name().unwrap().to_str().unwrap() {
        "gh" => github(path.parent().unwrap(), &args),
        "systemctl" => systemctl(path.parent().unwrap(), &args),
        program => build(program, &args),
    }
}
