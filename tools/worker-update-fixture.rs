use std::{
    env, fs,
    path::{Path, PathBuf},
    process::exit,
};

fn package_dir() -> Option<PathBuf> {
    let mut dir = env::current_exe().ok()?.parent()?.to_path_buf();
    loop {
        let manifest = dir.join("package.json");
        if let Ok(text) = fs::read_to_string(&manifest)
            && let Ok(value) = serde_json::from_str::<serde_json::Value>(&text)
            && value["name"].as_str() == Some("@earendil-works/pi-coding-agent")
        {
            return Some(dir);
        }
        if !dir.pop() {
            return None;
        }
    }
}

fn version_file(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!(".{name}.version"))
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if let Some(package) = package_dir() {
        match args.get(1).map(String::as_str) {
            Some("--version") => print!("{}", fs::read_to_string(package.join("VERSION")).unwrap()),
            Some("update") => {
                if let Some(log) = env::var_os("FAKE_UPDATE_LOG") {
                    let mut lines = String::new();
                    for key in [
                        "PI_CODING_AGENT_DIR",
                        "PI_SELF_UPDATE_COMMAND",
                        "NODE_OPTIONS",
                        "AC_WORKER_PI",
                        "AC_OVERLORD",
                        "OPENGATEWAY_API_KEY",
                    ] {
                        lines.push_str(&format!("{key}={}\n", env::var(key).unwrap_or_default()));
                    }
                    fs::write(log, lines).unwrap();
                }
                if env::var("FAKE_FAIL_PI").as_deref() == Ok("1") {
                    eprintln!("fail");
                    exit(1);
                }
                fs::write(package.join("VERSION"), "1.1.0\n").unwrap();
            }
            _ => {}
        }
        return;
    }
    let current = env::current_exe().unwrap();
    let name = current.file_name().unwrap().to_str().unwrap();
    match name {
        "ac" => {
            if args.get(1).map(String::as_str) == Some("worker")
                && args.get(2).map(String::as_str) == Some("survey")
            {
                let unrecognized = env::var("FAKE_UNRECOGNIZED").unwrap_or_default();
                let pi = if unrecognized == "pi" {
                    "unverified"
                } else {
                    "recognized"
                };
                let agy = if unrecognized == "agy" {
                    "unverified"
                } else {
                    "recognized"
                };
                let credits = if env::var("FAKE_MISSING_CREDIT").as_deref() == Ok("1") {
                    "{}".to_string()
                } else if env::var("FAKE_BAD_CREDIT").as_deref() == Ok("1") {
                    r#"{"snapshot":{}}"#.to_string()
                } else {
                    r#"{"snapshot":{"currency":"USD","balance_micros":1000000,"credit_limit_micros":null,"available_balance_micros":1000000,"model_credits":[],"key_status":"active","suspension_reason":null,"spending_limit":null}}"#.to_string()
                };
                println!(
                    r#"{{"agents":{{"pi":{{"configured":true,"profile":"{pi}","credits":{credits}}},"agy":{{"configured":true,"profile":"{agy}"}},"codex":{{"configured":true,"profile":"recognized"}}}}}}"#
                );
            } else {
                exit(2);
            }
        }
        "pgrep" => {
            let wanted = args.get(2).map(String::as_str).unwrap_or_default();
            if let Ok(text) = fs::read_to_string(env::var("FAKE_PGREP_FILE").unwrap_or_default()) {
                for line in text.lines() {
                    let mut fields = line.split_whitespace();
                    if fields.next() == Some(wanted)
                        && let Some(pid) = fields.next()
                    {
                        println!("{pid}");
                    }
                }
            }
        }
        "agy" | "codex" => {
            let file = version_file(current.parent().unwrap(), name);
            match args.get(1).map(String::as_str) {
                Some("--version") => print!("{}", fs::read_to_string(&file).unwrap()),
                Some("update") => {
                    let flag = if name == "agy" {
                        "FAKE_FAIL_AGY"
                    } else {
                        "FAKE_FAIL_CODEX"
                    };
                    if env::var(flag).as_deref() == Ok("1") {
                        exit(1);
                    }
                    fs::write(&file, "1.1.0\n").unwrap();
                }
                _ => {}
            }
        }
        "pi" => {
            if args.get(1).map(String::as_str) == Some("--version") {
                println!("1.10.0");
            } else {
                eprintln!("worker-pi-must-not-update");
                exit(9);
            }
        }
        other => panic!("unknown worker fixture {other}"),
    }
}
