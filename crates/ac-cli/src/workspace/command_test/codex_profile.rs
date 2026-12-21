use super::*;
use std::fs;

const KEY: &str = "gate-secret-value";

fn fixture(root: &Path) {
    let bin = root.join("node/v24/bin");
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("codex"), AGENT).unwrap();
    fs::set_permissions(bin.join("codex"), PermissionsExt::from_mode(0o755)).unwrap();
    fs::write(
        root.join(".profile"),
        "echo rc noise\nPATH=\"$HOME/node/v24/bin:$PATH\"\n",
    )
    .unwrap();
    import_key(root, KEY);
    fs::write(
        root.join("codex-home/og.config.toml"),
        "model_provider = \"gate\"\n[model_providers.gate]\nbase_url = \"https://gate.test/v1\"\nenv_key = \"GATE_KEY\"\n",
    )
    .unwrap();
    fs::write(root.join("codex-profile"), "").unwrap();
}

fn vault(root: &Path, args: &[&str], document: &str) {
    use std::io::Write;
    let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
        .env("HOME", root)
        .arg("vault")
        .args(args)
        .args(["ac", "worker-codex"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(document.as_bytes())
        .unwrap();
    assert!(child.wait().unwrap().success(), "vault {args:?}");
}

fn import_key(root: &Path, value: &str) {
    vault(root, &["import"], &format!("export GATE_KEY='{value}'\n"));
}

fn ac(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command
        .args(args)
        .env_clear()
        .env("HOME", root)
        .env("PATH", "/usr/bin:/bin")
        .env("SHELL", "/bin/sh")
        .env("CODEX_HOME", root.join("codex-home"))
        .env("AC_WORKER_PROFILE_CODEX", "og")
        .env("AC_WORKER_AGENTS", root.join("agents.json"))
        .env("AC_SLOTS", root.join("slots"))
        .env(
            "AC_OVERLORD",
            fs::read_to_string(root.join("overlord")).unwrap(),
        );
    command
}

fn row(root: &Path, change: impl FnOnce(&mut Command)) -> Value {
    let mut command = ac(root, &["worker", "list"]);
    change(&mut command);
    let output = command.output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(!String::from_utf8_lossy(&output.stdout).contains(KEY));
    let rows: Vec<Value> = serde_json::from_slice(&output.stdout).unwrap();
    rows.into_iter().find(|r| r["agent"] == "codex").unwrap()
}

fn reading(root: &Path) -> Value {
    let output = ac(root, &["worker", "survey"]).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8_lossy(&output.stdout);
    for private in [KEY, "gate.test", "node/v24", "GATE_KEY"] {
        assert!(!text.contains(private), "{private} in {text}");
    }
    serde_json::from_str::<Value>(&text).unwrap()["agents"]["codex"].clone()
}

fn enter(root: &Path, name: &str) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "enter", name])
        .env_clear()
        .env("AC_SLOTS", root.join("slots"))
        .env("HOME", root.join("wrong"))
        .env("PATH", "/usr/bin:/bin")
        .env("SHELL", "/bin/cat")
        .env("GATE_KEY", "a-key-of-the-pane-environment")
        .env("TMUX_PANE", "%5")
        .output()
        .unwrap()
}

#[test]
fn a_profile_only_codex_is_found_bound_to_its_provider_and_entered_with_its_key() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    fixture(&root);
    let stand = Overlord::start(&w, vec![]);

    let found = row(&root, |_| {});
    assert_eq!(found["recognized"], true, "{found}");
    assert_eq!(
        found["route"],
        json!({"profile":"og","provider":"gate","readable":false,"key":"GATE_KEY"})
    );
    let account = found["account"].as_str().unwrap().to_owned();
    assert_ne!(
        account, "codex:1a40d318853e04e906f7",
        "not the default sign-in"
    );
    let no_shell = row(&root, |c| {
        c.env_remove("SHELL");
    });
    assert_eq!(no_shell["problem"], "Worker CLI is not installed");
    let unnamed = row(&root, |c| {
        c.env("AC_WORKER_PROFILE_CODEX", "absent");
    });
    assert_eq!(unnamed["recognized"], false);
    assert!(unnamed["account"].is_null(), "{unnamed}");
    assert!(unnamed["problem"].as_str().unwrap().contains("profile"));

    let claude = |root: &Path| {
        let output = ac(root, &["worker", "list"]).output().unwrap();
        let rows: Vec<Value> = serde_json::from_slice(&output.stdout).unwrap();
        rows.into_iter().find(|r| r["agent"] == "claude").unwrap()
    };
    let other_cli = claude(&root);
    let keys = root.join(".config/agent-company/vault");
    let keyless = |why: &str| {
        let shell_file = format!("export GATE_KEY={KEY}\n");
        fs::write(root.join(".zshenv"), &shell_file).unwrap();
        let read = row(&root, |c| {
            c.env("GATE_KEY", KEY);
        });
        assert_eq!(read["recognized"], false, "{why}: {read}");
        assert!(
            read["problem"]
                .as_str()
                .unwrap()
                .contains("ac vault import ac worker-<CLI>"),
            "{why}: {read}"
        );
        assert_eq!(claude(&root), other_cli, "{why}: another CLI is unchanged");
        assert_eq!(reading(&root)["profile"], "keyless", "{why}");
    };
    fs::set_permissions(&keys, PermissionsExt::from_mode(0o755)).unwrap();
    keyless("a vault others can read is not opened");
    fs::set_permissions(&keys, PermissionsExt::from_mode(0o700)).unwrap();
    vault(&root, &["import"], "OTHER=value\n");
    keyless("the vault lacks the variable, whatever a shell file or the environment holds");
    vault(&root, &["import"], &format!("GATE_KEY={KEY} # note\n"));
    assert_eq!(row(&root, |_| {})["account"], account);
    vault(&root, &["delete"], "");
    keyless("no vault entry");
    let source = tempfile::tempdir().unwrap();
    vault(
        source.path(),
        &["import"],
        &format!("GATE_KEY={KEY} # note\n"),
    );
    let delivered = Command::new(env!("CARGO_BIN_EXE_ac"))
        .env("HOME", source.path())
        .args(["vault", "deliver", "ac", "worker-codex", "--", "env"])
        .arg(format!("HOME={}", root.display()))
        .args([
            env!("CARGO_BIN_EXE_ac"),
            "vault",
            "import",
            "ac",
            "worker-codex",
        ])
        .output()
        .unwrap();
    assert!(delivered.status.success());
    assert!(delivered.stdout.is_empty() && delivered.stderr.is_empty());
    assert_eq!(row(&root, |_| {})["account"], account);

    let unchosen = row(&root, |c| {
        c.env_remove("AC_WORKER_PROFILE_CODEX");
    });
    assert_eq!(unchosen["recognized"], false, "{unchosen}");
    assert!(unchosen["account"].is_null());
    assert!(unchosen["problem"].as_str().unwrap().contains("names none"));
    let own = row(&root, |c| {
        c.env("AC_WORKER_PROFILE_CODEX", "-");
    });
    assert_eq!(own["account"], "codex:1a40d318853e04e906f7");
    assert!(own["route"].is_null(), "{own}");

    let unlisted = reading(&root);
    assert_eq!(unlisted["profile"], "recognized");
    assert_eq!(unlisted["configured"], false);
    assert_eq!(
        unlisted["route"],
        json!({"profile":"og","provider":"gate","readable":false,"listed":false})
    );
    w.start();
    seat_loop::ready_task(&w);
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":77,"started":5,"cwd":root.join("slots/1")}),
    )]);
    let board = |w: &Workspace| {
        let view = w.show();
        view["seat"]["machines"][0]["agents"]
            .as_array()
            .and_then(|agents| agents.iter().find(|a| a["name"] == "codex").cloned())
            .filter(|a| !a["profile"].is_null())
    };
    let shown = until("the first survey", || board(&w));
    assert_eq!(shown["availability"], "Profile not allowed", "{shown}");
    assert_eq!(shown["route"]["profile"], "og");
    let named = |change: &dyn Fn(&mut Command)| {
        let mut start = ac(&root, &["worker", "start"]);
        start
            .arg(&w.store)
            .arg(&w.endpoint)
            .arg(w.credential(STARTER))
            .args(["probe", TASK, "codex", "%1"]);
        change(&mut start);
        String::from_utf8_lossy(&start.output().unwrap().stderr).into_owned()
    };
    let unchosen = named(&|c| {
        c.env_remove("AC_WORKER_PROFILE_CODEX");
    });
    assert!(unchosen.contains("names none"), "{unchosen}");

    let mut discovering = ac(&root, &["worker", "start"]);
    discovering
        .arg(&w.store)
        .arg(&w.endpoint)
        .arg(w.credential(STARTER))
        .args(["probe", TASK, "%1"])
        .env_remove("AC_WORKER_AGENTS");
    let refused = discovering.output().unwrap();
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("No enabled worker CLI"),
        "{refused:?}"
    );
    seat_loop::enable(&w);
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert!(
        stand.posts(201).is_empty(),
        "an unlisted profile starts nothing"
    );
    w.stop();

    fs::write(
        root.join("agents.json"),
        json!([{"agent":"codex","account":account,"enabled":true}]).to_string(),
    )
    .unwrap();
    assert_eq!(reading(&root)["route"]["listed"], true);
    w.start();
    let shown = until("the listed survey", || {
        board(&w).filter(|a| a["route"]["listed"] == true)
    });
    assert_eq!(shown["availability"], "Fit", "{shown}");
    assert_eq!(
        shown["route"],
        json!({"profile":"og","provider":"gate","readable":false,"listed":true})
    );
    let (_, record) = super::super::delivery::worker_helpers::worker_record(&stand, TASK);
    assert_eq!(record["agent"], "codex");
    assert_eq!(record["account_binding"]["route"]["profile"], "og");
    assert!(
        !record.to_string().contains(KEY),
        "the key is never recorded"
    );
    let entered = super::super::delivery::worker_helpers::worker_entry(&stand);
    let name = entered["text"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .last()
        .unwrap()
        .to_owned();

    import_key(&root, "another-key");
    let refused = enter(&root, &name);
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("login does not match"),
        "{refused:?}"
    );
    let seen = root.join("slots/1/seen");
    assert!(!seen.exists());
    import_key(&root, KEY);

    let path = record["account_binding"]["path"].as_str().unwrap();
    assert!(
        path.starts_with(&format!("{}/node/v24/bin:", root.display())),
        "{path}"
    );
    fs::write(root.join("slots/1/go"), "").unwrap();
    let output = enter(&root, &name);
    assert!(output.status.success(), "{output:?}");
    let argv = fs::read_to_string(&seen).unwrap();
    let argv: Vec<_> = argv.lines().skip(1).take(3).collect();
    assert_eq!(argv, ["--profile", "og", "--no-daemon"]);
    let variables = fs::read_to_string(root.join("slots/1/seen.env")).unwrap();
    assert!(
        variables.lines().any(|name| name == "GATE_KEY"),
        "the key this reading matched reaches the child: {variables}"
    );
    w.stop();
}

#[test]
fn a_profile_with_unbound_auth_is_neither_listed_nor_selected() {
    use sha2::{Digest, Sha256};
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    fixture(&root);
    let stand = Overlord::start(&w, vec![]);
    fs::write(
        root.join("codex-home/og.config.toml"),
        "model_provider = \"gate\"\n[model_providers.gate]\nbase_url = \"https://gate.test/v1\"\nexperimental_bearer_token = \"direct-secret-token\"\ncredential_file = \"/secret/credentials.json\"\n[model_providers.gate.auth]\ncommand = \"direct-secret-command\"\nargs = [\"direct-secret-argument\"]\n",
    )
    .unwrap();
    let digest = Sha256::digest(b"profile\0gate\0https://gate.test/v1\0");
    let mut old = "codex:".to_owned();
    for byte in &digest[..10] {
        old.push_str(&format!("{byte:02x}"));
    }
    let entries = json!([{"agent":"codex","account":old,"enabled":true}]);
    fs::write(root.join("agents.json"), entries.to_string()).unwrap();
    let denied = row(&root, |_| {});
    assert_eq!(denied["recognized"], false, "{denied}");
    assert!(denied["account"].is_null(), "{denied}");
    let problem = denied["problem"].as_str().unwrap();
    assert!(
        problem.contains("authentication method other than env_key"),
        "{denied}"
    );
    let surveyed = reading(&root);
    assert_eq!(surveyed["profile"], "auth", "{surveyed}");
    for private in [
        "direct-secret-token",
        "direct-secret-command",
        "direct-secret-argument",
        "/secret/credentials.json",
    ] {
        assert!(
            !denied.to_string().contains(private),
            "{private} in {denied}"
        );
        assert!(
            !surveyed.to_string().contains(private),
            "{private} in {surveyed}"
        );
    }
    w.start();
    seat_loop::ready_task(&w);
    let named = |change: &dyn Fn(&mut Command)| {
        let mut start = ac(&root, &["worker", "start"]);
        start
            .arg(&w.store)
            .arg(&w.endpoint)
            .arg(w.credential(STARTER))
            .args(["probe", TASK, "codex", "%1"])
            .env("AC_REPOSITORIES", root.join("repositories.json"));
        change(&mut start);
        let output = start.output().unwrap();
        (
            output.status.success(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    };
    let nothing_started = |why: &str| {
        assert!(!stand.requested_window(), "{why}: a window was requested");
        let slots = ac(&root, &["slot", "list"]).output().unwrap();
        assert!(
            !String::from_utf8_lossy(&slots.stdout).contains("probe"),
            "{why}: a slot is held"
        );
    };
    fs::write(root.join("agents.json"), "[").unwrap();
    let (started, said) = named(&|_| {});
    assert!(
        !started && said.contains("authentication method other than env_key"),
        "{said}"
    );
    assert!(!said.contains("direct-secret"), "{said}");
    nothing_started("the auth refusal");
    let (_, unmapped) = named(&|c| {
        c.env_remove("AC_REPOSITORIES");
    });
    assert_eq!(
        unmapped, said,
        "the auth refusal precedes the checkout lookup"
    );
    fs::write(root.join("agents.json"), entries.to_string()).unwrap();
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":77,"started":5,"cwd":root.join("slots/1")}),
    )]);
    seat_loop::enable(&w);
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert!(
        stand.posts(201).is_empty(),
        "an unbound profile starts nothing"
    );
    w.stop();
}

#[test]
fn a_named_start_of_an_unreadable_profile_needs_this_hosts_enabled_entry() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    fixture(&root);
    let stand = Overlord::start(&w, vec![]);
    w.start();
    seat_loop::ready_task(&w);
    let account = row(&root, |_| {})["account"].as_str().unwrap().to_owned();
    let named = |change: &dyn Fn(&mut Command)| {
        let mut start = ac(&root, &["worker", "start"]);
        start
            .arg(&w.store)
            .arg(&w.endpoint)
            .arg(w.credential(STARTER))
            .args(["probe", TASK, "codex", "%1"])
            .env("AC_REPOSITORIES", root.join("repositories.json"));
        change(&mut start);
        let output = start.output().unwrap();
        (
            output.status.success(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    };
    let nothing_started = |why: &str| {
        assert!(!stand.requested_window(), "{why}: a window was requested");
        let slots = ac(&root, &["slot", "list"]).output().unwrap();
        assert!(
            !String::from_utf8_lossy(&slots.stdout).contains("probe"),
            "{why}: a slot is held"
        );
    };
    let allowlist = |entries: Value| {
        fs::write(root.join("agents.json"), entries.to_string()).unwrap();
    };
    let refusal = "ac cannot read its usage";

    let (started, said) = named(&|_| {});
    assert!(
        !started && said.contains(refusal),
        "another account: {said}"
    );
    nothing_started("the allowlist names the default sign-in");
    let (_, unmapped) = named(&|c| {
        c.env_remove("AC_REPOSITORIES");
    });
    assert_eq!(unmapped, said, "the refusal precedes the checkout lookup");

    allowlist(json!([{"agent":"codex","account":account,"enabled":false}]));
    let (started, said) = named(&|_| {});
    assert!(!started && said.contains(refusal), "disabled: {said}");
    nothing_started("the entry is disabled, as Skip leaves it");

    let (started, said) = named(&|c| {
        c.env_remove("AC_WORKER_AGENTS");
    });
    assert!(!started && said.contains(refusal), "discovery: {said}");
    nothing_started("discovery names no account");

    fs::write(root.join("agents.json"), "[").unwrap();
    let (started, said) = named(&|_| {});
    assert!(!started, "an allowlist that cannot be read: {said}");
    nothing_started("the allowlist cannot be read");
    let (_, own) = named(&|c| {
        c.env("AC_WORKER_PROFILE_CODEX", "-")
            .env_remove("AC_REPOSITORIES");
    });
    assert!(
        own.contains("no checkout"),
        "a readable sign-in reads no allowlist: {own}"
    );
    nothing_started("the probe has no checkout");

    allowlist(json!([{"agent":"codex","account":account,"enabled":true}]));
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":77,"started":5,"cwd":root.join("slots/1")}),
    )]);
    let (started, said) = named(&|_| {});
    assert!(started, "{said}");
    let (_, record) = super::super::delivery::worker_helpers::worker_record(&stand, TASK);
    assert_eq!(record["agent"], "codex");
    assert_eq!(record["account_binding"]["account"], account);
    assert_eq!(record["account_binding"]["route"]["profile"], "og");
    assert!(!record.to_string().contains(KEY));
    w.stop();
}
