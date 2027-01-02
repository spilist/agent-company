//! Process doubles for the landing and upgrade tests. Each test owns its links and state.
mod fixture_log;
mod github_cases;
mod landing_cases;
mod landing_screen;
mod unit_cases;
mod upgrade_cases;
use fixture_log::{append, record_request};
use std::{
    env, fs,
    io::{self, Write},
    path::Path,
    process::exit,
};
fn record_argc_then_nul_terminated_argv(args: &[&str]) {
    let mut log = append(Path::new(&env::var_os("ARGV_LOG").unwrap()));
    write!(log, "{}\0", args.len()).unwrap();
    for arg in args {
        write!(log, "{arg}\0").unwrap();
    }
}
fn github(dir: &Path, args: &[&str]) {
    if let ["run", "rerun", run, "--failed", ..] = args {
        writeln!(append(&dir.join("reruns")), "{run}").unwrap();
        return;
    }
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
    if queue && dir.join("lanes").exists() && landing_cases::lane(dir, method, path) {
        return;
    }
    let key = match (*method, path, rest) {
        (
            "GET",
            "pulls/7/reviews?per_page=1" | "pulls/8/reviews?per_page=1",
            ["--jq", "map({id})"],
        ) => "reviews",
        (
            "GET",
            "pulls/7/comments?per_page=1" | "pulls/8/comments?per_page=1",
            ["--jq", "map({id})"],
        ) => "inline",
        ("GET", query, []) if queue && query.starts_with("pulls?") => {
            if let Ok(phase) = fs::read_to_string(dir.join("advance-on")) {
                let git = |args: &[&str]| {
                    let out = std::process::Command::new("/usr/bin/git")
                        .current_dir(dir.join("builtin-checkout/.git/origin"))
                        .args(args)
                        .output()
                        .unwrap();
                    assert!(out.status.success());
                    out.stdout
                };
                let pushed = !git(&["for-each-ref", "refs/heads/ac-report-*"]).is_empty();
                if pushed == (phase == "create") {
                    git(&["update-ref", "refs/heads/main", "refs/heads/next"]);
                    fs::rename(dir.join("advance-on"), dir.join("advanced")).unwrap();
                }
            }
            let branch = query
                .split_once("%3A")
                .unwrap()
                .1
                .split('&')
                .next()
                .unwrap();
            if dir.join("fail-lookup").exists() {
                exit(1);
            }
            landing_cases::gate(dir, "gate-lookup", branch);
            if let Ok(pr) = fs::read_to_string(dir.join(branch)) {
                print!("[{pr}]");
            } else {
                writeln!(append(&dir.join("missing-pr")), "{branch}").unwrap();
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
        ("GET", "pulls/7" | "pulls/8", []) => {
            if dir.join("sent").exists() {
                "merged"
            } else {
                "pr"
            }
        }
        ("GET", "git/commits/3333333333333333333333333333333333333333", []) => "commit",
        (
            "GET",
            "pulls/7/files?per_page=100&page=1" | "pulls/8/files?per_page=100&page=1",
            ["--jq", "map({filename, previous_filename, status})"],
        ) => "files",
        (
            "GET",
            "issues/7/comments?per_page=100&page=1" | "issues/8/comments?per_page=100&page=1",
            [
                "--jq",
                "map({id, body, created_at, updated_at, html_url, performed_via_github_app: {id: .performed_via_github_app.id}, user: {login: .user.login}})",
            ],
        ) => {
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
        ("GET", query, [])
            if query.starts_with("actions/workflows/verify.yml/runs?event=push&head_sha=") =>
        {
            if dir.join("count-polls").exists() {
                writeln!(append(&dir.join("polls")), "poll").unwrap();
            }
            "main"
        }
        ("POST", "actions/runs/9/cancel", []) => {
            writeln!(append(&dir.join("cancelled")), "9").unwrap();
            "ci"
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
        ["--user", "start", units @ ..]
            if units == expected && dir.join("disable-on-restart").exists() =>
        {
            writeln!(append(&dir.join("workspace.env")), "AC_NO_TERMINALS=1").unwrap();
        }
        ["--user", "stop" | "start", units @ ..] if units == expected => (),
        _ => panic!("unexpected systemctl arguments {args:?}"),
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
            "unit" => unit_cases::run(&kind, dir, &args),
            "argv" => record_argc_then_nul_terminated_argv(&args),
            "tailscale" => {
                let tailnet = env::var("FIXTURE_TAILNET").unwrap_or_else(|_| "tail.test".into());
                let host = env::var("FIXTURE_HOST").unwrap_or_else(|_| "alpha".into());
                println!(
                    "{{\"MagicDNSSuffix\":\"{tailnet}\",\"Self\":{{\"HostName\":\"{host}\"}}}}"
                );
            }
            _ => panic!("unknown fixture {kind}"),
        };
    }
    if name == "git"
        && matches!(args[..], ["-C", _, "fetch", "--no-tags", "origin", ..])
        && let Some(root) = env::var_os("SERIAL_FIXTURE")
    {
        let root = Path::new(&root);
        let pause = root.join("pause-block-fetch");
        if pause.exists()
            && fs::read_dir(root.join("store"))
                .unwrap()
                .flatten()
                .any(|file| {
                    let name = file.file_name().to_string_lossy().into_owned();
                    name.starts_with("arrival-") && name.ends_with(".json")
                })
        {
            fs::rename(pause, root.join("fetch-paused")).unwrap();
            let until = std::time::Instant::now() + std::time::Duration::from_secs(25);
            while !root.join("resume-fetch").exists() {
                assert!(std::time::Instant::now() < until);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
    }
    match name {
        "ac" if args.starts_with(&["workspace", "serve"]) => {
            if args
                .get(3)
                .is_some_and(|assets| Path::new(assets).join("exit-after-ready").is_file())
            {
                println!("Workspace listening on fixture");
            }
            eprintln!("cannot open store");
            exit(23);
        }
        "ac" if args.starts_with(&["workspace", "key"]) => {
            let root = env::var_os("SERIAL_FIXTURE").unwrap();
            let mode = fs::read_to_string(Path::new(&root).join("output-mode")).unwrap();
            if mode == "candidate-exit-key" {
                eprintln!("fixture key unreadable");
                exit(1);
            }
            println!("fixture-token");
        }
        "arrival" => landing_cases::arrival(path, &args),
        "claude" => {}
        "store-user" => landing_screen::store_user(&args),
        program @ ("cargo" | "node")
            if env::var_os("SERIAL_FIXTURE").is_some()
                && !args.starts_with(&["xtask", "upgrade"]) =>
        {
            landing_screen::run(
                Path::new(&env::var_os("SERIAL_FIXTURE").unwrap()),
                program,
                &args,
            )
        }
        "uname" => println!("{}", env::var("FIXTURE_OS").unwrap()),
        "hostname" => println!("build"),
        "tailscale" => println!(
            r#"{{"Self":{{"DNSName":"test.test.invalid."}},"MagicDNSSuffix":"test.invalid"}}"#
        ),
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
            ["close-wait"] => {
                use std::os::unix::process::CommandExt;
                print!("partial");
                io::stdout().flush().unwrap();
                panic!(
                    "{}",
                    std::process::Command::new("cat")
                        .stdout(std::process::Stdio::null())
                        .exec()
                );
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
            ["diagnostic"] => {
                eprintln!("missing browser");
                exit(1);
            }
            ["diagnostic-tail"] => {
                eprint!("{}", "warning ".repeat(1000));
                eprintln!("late dependency failure");
                println!("stdout-only cause");
                exit(1);
            }
            ["diagnostic-sustained"] => {
                let warning = [b'x'; 8192];
                for _ in 0..1024 {
                    std::io::stderr().write_all(&warning).unwrap();
                }
                eprintln!("last dependency failure");
                std::thread::sleep(std::time::Duration::from_secs(30));
            }
            ["workspace", "key", _] => {
                println!("secret-key");
                eprintln!("key store unreadable");
                exit(1);
            }
            ["wrapper"] => {
                use std::os::unix::process::CommandExt;
                let mut server = std::process::Command::new(path)
                    .arg("sleep-server")
                    .process_group(0)
                    .spawn()
                    .unwrap();
                fs::write(
                    env::var("FIXTURE_SERVER_PID").unwrap(),
                    server.id().to_string(),
                )
                .unwrap();
                std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink()).unwrap();
                let _ = server.kill();
                let _ = server.wait();
            }
            ["sleep-server"] => {
                std::thread::sleep(std::time::Duration::from_secs(30));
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
        "git" if env::var_os("SERIAL_FIXTURE").is_none() => upgrade_cases::build("git", &args),
        "git" if args.starts_with(&["remote", "get-url"]) => {
            println!("https://github.com/spilist/agent-company.git")
        }
        "git" => {
            if args.contains(&"push") {
                writeln!(append(&path.parent().unwrap().join("pushes")), "push").unwrap();
            }
            exit(
                std::process::Command::new("/usr/bin/git")
                    .args(&args)
                    .status()
                    .unwrap()
                    .code()
                    .unwrap(),
            )
        }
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
            let page = args.iter().find_map(|arg| arg.rsplit_once("&page="));
            let out = page.map_or("out".to_owned(), |(_, page)| format!("out-{page}"));
            print!("{}", fs::read_to_string(dir.join(out)).unwrap());
        }
        "gh" if env::var_os("SERIAL_FIXTURE").is_some() => {
            github(Path::new(&env::var_os("SERIAL_FIXTURE").unwrap()), &args)
        }
        "gh" => github(path.parent().unwrap(), &args),
        "systemctl" => systemctl(path.parent().unwrap(), &args),
        program => upgrade_cases::build(program, &args),
    }
}
