//! A machine where Codex is used only through a profile billed by another provider, and whose
//! service PATH no longer holds Codex: the login shell finds the CLI and the provider key, the
//! profile is its own account, and only this host's allowlist opens a start without a reading.
use super::*;
use std::fs;

const KEY: &str = "gate-secret-value";

fn fixture(root: &Path) {
    let bin = root.join("node/v24/bin");
    fs::create_dir_all(&bin).unwrap();
    // The shared stand-in records its directory, its arguments and the names of its variables.
    fs::write(bin.join("codex"), AGENT).unwrap();
    fs::set_permissions(bin.join("codex"), PermissionsExt::from_mode(0o755)).unwrap();
    // The fixture's own stand-in sits on a PATH this service does not have.
    fs::write(
        root.join(".profile"),
        format!("echo rc noise\nexport GATE_KEY={KEY}\nPATH=\"$HOME/node/v24/bin:$PATH\"\n"),
    )
    .unwrap();
    fs::write(
        root.join("codex-home/og.config.toml"),
        "model_provider = \"gate\"\n[model_providers.gate]\nbase_url = \"https://gate.test/v1\"\nenv_key = \"GATE_KEY\"\n",
    )
    .unwrap();
    fs::write(root.join("codex-profile"), "").unwrap();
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
    // Only the two labels leave the host: no key, address, account or path.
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
        // The pane's own shell differs from the starter's; entry asks the one the binding recorded.
        .env("SHELL", "/bin/cat")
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

    // Recognition: the service PATH lacks Codex, the login shell has it.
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
    // A profile that cannot be read is a refusal, never the default sign-in.
    let unnamed = row(&root, |c| {
        c.env("AC_WORKER_PROFILE_CODEX", "absent");
    });
    assert_eq!(unnamed["recognized"], false);
    assert!(unnamed["account"].is_null(), "{unnamed}");
    assert!(unnamed["problem"].as_str().unwrap().contains("profile"));

    // A key that only one process's environment holds is not read: the pane would lack it, so
    // the reading says so before anything starts instead of a start the pane then refuses.
    let exported = fs::read_to_string(root.join(".profile")).unwrap();
    let line = format!("export GATE_KEY={KEY}\n");
    fs::write(root.join(".profile"), exported.replace(&line, "")).unwrap();
    let keyless = row(&root, |c| {
        c.env("GATE_KEY", KEY);
    });
    assert_eq!(keyless["recognized"], false, "{keyless}");
    assert!(
        keyless["problem"]
            .as_str()
            .unwrap()
            .contains("provider key")
    );
    fs::write(root.join(".profile"), exported).unwrap();

    // Profiles exist here: with none named nothing guesses the default sign-in, which the
    // allowlist of this fixture still enables. Only an explicit `-` chooses it.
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

    // The allowlist still names the default sign-in: the profile is seen and not allowed.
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
    // A named start binds the same way: it is refused where no sign-in is chosen, and with the
    // profile it passes the binding and stops only at this probe's missing checkout.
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
    let bound = named(&|_| {});
    assert!(bound.contains("no checkout"), "{bound}");

    // Without an allowlist nothing names the account, so discovery never opens it either.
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

    // Listed by this host: it starts without a usage reading, and the board says which profile.
    fs::write(
        root.join("agents.json"),
        json!([{"agent":"codex","account":account,"enabled":true}]).to_string(),
    )
    .unwrap();
    assert_eq!(reading(&root)["route"]["listed"], true);
    w.start();
    // The restarted server first shows the survey it kept, taken while the profile was unlisted;
    // wait for the one it takes now, then judge that reading.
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

    // A key that changed since selection is another account: nothing is spawned.
    let profile = fs::read_to_string(root.join(".profile")).unwrap();
    fs::write(root.join(".profile"), profile.replace(KEY, "another-key")).unwrap();
    let refused = enter(&root, &name);
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("login does not match"),
        "{refused:?}"
    );
    let seen = root.join("slots/1/seen");
    assert!(!seen.exists());
    fs::write(root.join(".profile"), profile).unwrap();

    // The record carries the login shell's PATH, which entry gives the child.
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
