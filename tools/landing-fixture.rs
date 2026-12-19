//! Process doubles for the landing and upgrade tests. Each test owns its links and state.
mod github_cases;
mod landing_cases;
mod unit_cases;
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
fn record_request(dir: &Path, name: &str) -> ! {
    let path = dir.join(name);
    let pending = path.with_extension("pending");
    let mut file = fs::File::create_new(&pending).unwrap();
    if path.exists() {
        io::copy(&mut fs::File::open(&path).unwrap(), &mut file).unwrap();
    }
    io::copy(&mut io::stdin(), &mut file).unwrap();
    fs::rename(pending, path).unwrap();
    exit(1);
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
    let queue = env::var_os("SERIAL_FIXTURE").is_some();
    let retired = *method == "PATCH" || (path.starts_with("pulls/3") && rest.is_empty());
    if queue && (path.starts_with("pulls?state=open") || retired) {
        return unit_cases::retire(dir, args);
    }
    if queue
        && *method == "GET"
        && let Ok(prefix) = fs::read_to_string(dir.join("fail-read"))
        && path.starts_with(&prefix)
    {
        fs::rename(dir.join("fail-read"), dir.join("read-failed")).unwrap();
        exit(1);
    }
    let key = match (*method, path, rest) {
        ("GET", "pulls/7/reviews?per_page=1", []) => "reviews",
        ("GET", "pulls/7/comments?per_page=1", []) => "inline",
        ("GET", query, []) if queue && query.starts_with("pulls?") => {
            let branch = query
                .split_once("%3A")
                .unwrap()
                .1
                .split('&')
                .next()
                .unwrap();
            if let Ok(pr) = fs::read_to_string(dir.join(branch)) {
                print!("[{pr}]");
            } else {
                print!("[]");
            }
            return;
        }
        ("POST", "pulls", ["--input", "-"]) if queue => record_request(dir, "created"),
        ("GET", query, []) if queue && query.starts_with("git/commits/") => "commit",
        ("GET", query, [])
            if queue
                && query.starts_with("actions/workflows/verify.yml/runs?event=pull_request&") =>
        {
            "ci"
        }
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
            ["--jq", "map({filename, previous_filename, status})"],
        ) => "files",
        ("GET", "issues/7/comments?per_page=100&page=1", []) => {
            if !queue {
                writeln!(append(&dir.join("review-reads")), "read").unwrap();
            }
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
            if dir.join("count-polls").exists() {
                writeln!(append(&dir.join("polls")), "poll").unwrap();
            }
            "main"
        }
        ("GET", "actions/runs/9/jobs?per_page=100", []) => "jobs",
        ("GET", "actions/runs/8/attempts/1", []) => "original",
        ("GET", "actions/runs/8/attempts/1/jobs?per_page=100", []) => "original-jobs",
        ("GET", "actions/runs/8/jobs?per_page=100", []) => "push",
        ("PUT", "pulls/7/merge", ["--input", "-"]) => {
            let pending = "builtin-checkout/.git/ac-landing-pending";
            let hold = if queue { pending } else { "hold" };
            assert!(dir.join(hold).metadata().unwrap().len() > 0);
            record_request(dir, "sent");
        }
        _ => panic!("unexpected gh request {args:?}"),
    };
    print!("{}", fs::read_to_string(dir.join(key)).unwrap());
    if key == "inline" && dir.join("sent").exists() {
        writeln!(append(&dir.join("inline-reads")), "read").unwrap();
    }
    if key == "comments" && dir.join("next-comments").exists() {
        fs::rename(dir.join("next-comments"), dir.join(key)).unwrap();
    }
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
    // Leave usable output behind so the next step cannot mask an ignored exit status.
    let finish = |step: &str| {
        if outcome == step {
            exit(1);
        }
    };
    match (program, args) {
        ("cargo", ["xtask", "upgrade"]) => {
            let rev = env::var("AC_INSTALL_REVISION").unwrap();
            let gate = store.join("serial");
            if gate.is_file() {
                fs::File::open(gate).unwrap().lock().unwrap();
            }
            let pending = store.join("runtime/upgrade-pending");
            assert!(
                fs::read_to_string(&pending)
                    .unwrap()
                    .trim_end()
                    .ends_with(&rev)
            );
            if outcome == "compiler" {
                exit(1);
            }
            if let Some(xtask) = env::var_os("XTASK") {
                let status = std::process::Command::new(xtask)
                    .arg("upgrade")
                    .status()
                    .unwrap();
                exit(status.code().unwrap_or(1));
            }
            assert_eq!(env::var("AC_UPGRADE_REVISION").unwrap(), rev);
            if store.join("check-settings").is_file() {
                assert_eq!(
                    Path::new(&env::var_os("AC_SETTINGS").unwrap()),
                    store.parent().unwrap().join("nondefault-settings.env")
                );
            }
            fs::create_dir_all(store.join("runtime/current")).unwrap();
            fs::write(store.join("runtime/current/revision"), rev).unwrap();
            fs::remove_file(pending).unwrap();
        }
        (
            "cargo",
            [
                "xtask",
                target @ ("bootstrap-tools" | "formal" | "context-hook-build"),
            ],
        ) => {
            writeln!(append(&store.join("calls")), "{target}").unwrap();
            if *target == "bootstrap-tools" {
                fs::write(".tools/ready", "").unwrap();
            }
            finish(target);
        }
        ("cargo", ["build", "--release", "--locked", "-p", "ac-cli"]) => {
            assert!(Path::new(".tools/ready").is_file());
            fs::write(".tools/upgrade-stage/release", "").unwrap();
            finish("release");
        }
        ("git", ["rev-parse", "--path-format=absolute", "--git-common-dir"]) => {
            println!("{}", store.parent().unwrap().join("primary/.git").display())
        }
        ("npm", ["--version"]) => {
            let pinned = env::args_os().next().is_some_and(|program| {
                Path::new(&program)
                    .parent()
                    .and_then(Path::file_name)
                    .is_some_and(|name| name == "pinned")
            });
            println!(
                "{}",
                if pinned && outcome != "npm-version" {
                    "12.2.3"
                } else {
                    "0.0.0"
                }
            );
        }
        (
            "npm",
            [
                "exec",
                "--yes",
                "--package=npm@12.2.3",
                "--",
                "printenv",
                "PATH",
            ],
        ) => {
            writeln!(append(&store.join("npm-resolutions")), "npm").unwrap();
            println!(
                "{}",
                env::current_dir().unwrap().join("bin/pinned").display()
            );
        }
        ("npm", ["--prefix", prefix, action @ ..]) => {
            if *prefix == "web" {
                assert_eq!(action, ["ci", "--ignore-scripts"]);
                writeln!(append(&store.join("calls")), "web-bootstrap").unwrap();
                return;
            }
            assert_eq!(*prefix, ".tools/upgrade-stage/web");
            assert!(Path::new(".tools/ready").is_file());
            let web = Path::new(prefix);
            let lock = fs::read(web.join("package-lock.json")).unwrap();
            assert_eq!(lock, b"new");
            let installed = web.join("node_modules/installed");
            match action {
                ["ci", "--ignore-scripts"] => {
                    fs::create_dir(web.join("node_modules")).unwrap();
                    fs::write(installed, lock).unwrap();
                    finish("dependency");
                }
                ["run", "workspace"] => {
                    assert_eq!(lock, fs::read(installed).unwrap());
                    assert!(web.join("../vendor/overlord/web/data").is_file());
                    fs::create_dir_all(web.join("dist/workspace")).unwrap();
                    finish("assets");
                }
                _ => panic!("unexpected npm action {args:?}"),
            }
        }
        ("ac", ["workspace", "upgrade", target, _, assets, rev]) => {
            assert_eq!(store, Path::new(target));
            assert!(Path::new(assets).is_dir());
            assert!(Path::new(".tools/upgrade-stage/release").is_file());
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

const READING: &str = r#"[{"screen":"level0","size":"1280x800","file":"level0-1280x800.png","overflow":0,"chrome":"","squares":[],"duplicateThread":false,"boardCounts":[],"smallestControls":[],"shortcuts":[]}]"#;
fn screen(root: &Path, program: &str, args: &[&str]) {
    match (program, args) {
        ("cargo", ["build", ..]) => {
            if !root.join("screen-ac").exists() {
                writeln!(append(&root.join("failed-builds")), "build").unwrap();
                exit(1);
            }
            fs::create_dir_all("target/debug").unwrap();
            fs::copy(root.join("screen-ac"), "target/debug/ac").unwrap();
        }
        ("npm", ["ci", "--ignore-scripts"]) => (),
        ("npm", ["run", "workspace"]) => {
            fs::create_dir_all("dist/workspace").unwrap();
            fs::write("dist/workspace/index.html", "<head></head>").unwrap();
        }
        ("node", [driver]) => {
            assert_eq!(
                Path::new(driver),
                root.join("builtin-checkout/web/playwright.config.ts")
            );
            let out = std::path::PathBuf::from(env::var_os("AC_LOOK_OUTDIR").unwrap());
            if root.join("pause-driver").exists() {
                writeln!(append(&root.join("failed-drivers")), "driver").unwrap();
                eprintln!("fixture browser unavailable");
                exit(1);
            }
            fs::write(env::var_os("AC_LOOK_MEASUREMENTS").unwrap(), READING).unwrap();
            for file in fs::read_dir(root.join("photos")).unwrap().flatten() {
                fs::copy(file.path(), out.join(file.file_name())).unwrap();
            }
            if out.ends_with("after") {
                fs::rename(root.join("paused"), root.join("ci")).unwrap();
            }
        }
        _ => panic!("unexpected screen command {program} {args:?}"),
    }
}

fn main() {
    let argv: Vec<_> = env::args().collect();
    let path = Path::new(&argv[0]);
    let resolved = (path.components().count() == 1)
        .then(|| {
            env::split_paths(&env::var_os("PATH").unwrap_or_default())
                .map(|dir| dir.join(path))
                .find(|p| p.is_file())
        })
        .flatten();
    let path = resolved.as_deref().unwrap_or(path);
    let args: Vec<_> = argv[1..].iter().map(String::as_str).collect();
    let name = path.file_name().unwrap().to_str().unwrap();
    if let Ok(kind) = fs::read_to_string(path.with_file_name(format!("{name}.fixture"))) {
        let dir = path.parent().unwrap();
        return match kind.split_once('-').unwrap().0 {
            "github" => github_cases::run(&kind, dir, &args),
            "case" => landing_cases::run(&kind, dir),
            "unit" => unit_cases::run(&kind, dir, &args),
            _ => panic!("unknown fixture {kind}"),
        };
    }
    match name {
        program @ ("cargo" | "npm" | "node")
            if env::var_os("SERIAL_FIXTURE").is_some() && !args.starts_with(&["xtask"]) =>
        {
            screen(
                Path::new(&env::var_os("SERIAL_FIXTURE").unwrap()),
                program,
                &args,
            )
        }
        "uname" => println!("{}", env::var("FIXTURE_OS").unwrap()),
        "tailscale" => println!(r#"{{"MagicDNSSuffix":"test.invalid"}}"#),
        "codex" => {
            assert_eq!(args, ["app-server"]);
            assert!(
                std::process::Command::new("fixture-runtime")
                    .status()
                    .unwrap()
                    .success()
            );
            let mut lines = io::stdin().lines();
            assert!(lines.next().unwrap().unwrap().contains("initialize"));
            println!(r#"{{"id":1}}"#);
            lines.next().unwrap().unwrap();
            assert!(
                lines
                    .next()
                    .unwrap()
                    .unwrap()
                    .contains("account/rateLimits/read")
            );
            println!(
                r#"{{"id":2,"result":{{"rateLimits":{{"primary":{{"windowDurationMins":300,"usedPercent":12}}}}}}}}"#
            );
        }
        "landing-fixture" => match args.as_slice() {
            ["inherited"] => {
                // The process group belongs to the bounded runner, which kills the writer.
                #[expect(
                    clippy::zombie_processes,
                    reason = "the writer must outlive its parent"
                )]
                std::process::Command::new("sleep")
                    .arg("10")
                    .spawn()
                    .unwrap();
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            ["close"] => {
                use std::os::unix::process::CommandExt;
                panic!(
                    "{}",
                    std::process::Command::new(path)
                        .arg("fail")
                        .stdout(std::process::Stdio::null())
                        .exec()
                );
            }
            ["fail"] => {
                std::thread::sleep(std::time::Duration::from_millis(100));
                exit(1);
            }
            _ => panic!("unexpected pipe fixture arguments"),
        },
        "slow-systemd" => {
            std::process::Command::new("sleep")
                .arg("10")
                .status()
                .unwrap();
        }
        "install.sh" => {
            assert!(args.is_empty());
            fs::write("../ran", env::var("AC_UPGRADE_REVISION").unwrap()).unwrap();
        }
        "systemd-run" => fs::write(path.with_file_name("args"), args.join("\n")).unwrap(),
        "unit-status"
            if path
                .with_file_name("store/runtime/upgrade-pending")
                .is_file() =>
        {
            println!("ActiveState=activating")
        }
        "unit-status" => println!(
            "LoadState=loaded\nActiveState=active\nSubState=exited\nResult=success\nExecMainStatus=0"
        ),
        "git" if env::var_os("SERIAL_FIXTURE").is_none() => build("git", &args),
        "git" if args.starts_with(&["remote", "get-url"]) => {
            println!("https://github.com/spilist/agent-company.git")
        }
        "git" => exit(
            std::process::Command::new("/usr/bin/git")
                .args(&args)
                .status()
                .unwrap()
                .code()
                .unwrap(),
        ),
        "fake-systemd-run" => landing_cases::launch(path.parent().unwrap(), &args),
        "gh-response" => {
            let dir = path.parent().unwrap();
            fs::write(dir.join("args"), args.join(" ")).unwrap();
            if args.contains(&"--input") {
                io::copy(&mut io::stdin(), &mut io::sink()).unwrap();
            }
            if let Ok(error) = fs::read_to_string(dir.join("err")) {
                eprintln!("{error}");
                exit(1);
            }
            print!("{}", fs::read_to_string(dir.join("out")).unwrap());
        }
        "gh" if env::var_os("SERIAL_FIXTURE").is_some() => {
            github(Path::new(&env::var_os("SERIAL_FIXTURE").unwrap()), &args)
        }
        "gh" => github(path.parent().unwrap(), &args),
        "systemctl" => systemctl(path.parent().unwrap(), &args),
        program => build(program, &args),
    }
}
