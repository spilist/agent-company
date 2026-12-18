use super::*;
use std::fs;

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
        .env("AC_WORKER_AGENTS", root.join("agents.json"))
        .env("AC_SLOTS", root.join("slots"))
        .env(
            "AC_OVERLORD",
            fs::read_to_string(root.join("overlord")).unwrap(),
        );
    command
}

fn setting<'a>(command: &'a mut Command, value: Option<&str>) -> &'a mut Command {
    match value {
        Some(value) => command.env("AC_WORKER_PROFILE_CODEX", value),
        None => command.env_remove("AC_WORKER_PROFILE_CODEX"),
    }
}

fn row(root: &Path, value: Option<&str>) -> Value {
    let mut command = ac(root, &["worker", "list"]);
    let output = setting(&mut command, value).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let rows: Vec<Value> = serde_json::from_slice(&output.stdout).unwrap();
    rows.into_iter().find(|r| r["agent"] == "codex").unwrap()
}

fn reading(root: &Path, value: Option<&str>) -> Value {
    let mut command = ac(root, &["worker", "survey"]);
    let output = setting(&mut command, value).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8_lossy(&output.stdout);
    for private in [
        "override-secret.example",
        "workspace-secret",
        "override-secret-token",
        &root.display().to_string(),
    ] {
        assert!(!text.contains(private), "{private} in {text}");
    }
    serde_json::from_str::<Value>(&text).unwrap()["agents"]["codex"].clone()
}

#[test]
fn a_default_config_is_accepted_and_an_override_is_refused() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    fixture(&root);
    let stand = Overlord::start(&w, vec![]);
    for value in [None, Some("-")] {
        let plain = row(&root, value);
        assert_eq!(plain["recognized"], true, "{plain}");
        assert_eq!(plain["account"], "codex:1a40d318853e04e906f7");
        assert!(plain["route"].is_null(), "{plain}");
        let surveyed = reading(&root, value);
        assert_eq!(surveyed["profile"], "recognized", "{surveyed}");
        assert_eq!(surveyed["configured"], true, "{surveyed}");
    }
    fs::write(
        root.join("codex-home/config.toml"),
        "model = \"m\"\ncli_auth_credentials_store = \"file\"\n",
    )
    .unwrap();
    let plain = row(&root, None);
    assert_eq!(plain["recognized"], true, "{plain}");
    assert_eq!(plain["account"], "codex:1a40d318853e04e906f7");
    fs::write(
        root.join("codex-home/config.toml"),
        "model_provider = \"gate\"\nopenai_base_url = \"https://override-secret.example/v1\"\nforced_chatgpt_workspace_id = \"workspace-secret\"\n[model_providers.gate]\nbase_url = \"https://override-secret.example/v1\"\nexperimental_bearer_token = \"override-secret-token\"\n",
    )
    .unwrap();
    let mut refusals = Vec::new();
    for value in [None, Some("-")] {
        let denied = row(&root, value);
        assert_eq!(denied["recognized"], false, "{denied}");
        assert!(denied["account"].is_null(), "{denied}");
        let problem = denied["problem"].as_str().unwrap();
        assert!(
            problem.contains("own login route is overridden"),
            "{denied}"
        );
        assert!(!denied.to_string().contains("override-secret"));
        assert!(!denied.to_string().contains("workspace-secret"));
        assert!(!denied.to_string().contains(&root.display().to_string()));
        let surveyed = reading(&root, value);
        assert_eq!(surveyed["profile"], "own", "{surveyed}");
        w.start();
        seat_loop::ready_task(&w);
        let named = |value: Option<&str>, mapped: bool| {
            let mut start = ac(&root, &["worker", "start"]);
            start
                .arg(&w.store)
                .arg(&w.endpoint)
                .arg(w.credential(STARTER))
                .args(["probe", TASK, "codex", "%1"]);
            setting(&mut start, value);
            if mapped {
                start.env("AC_REPOSITORIES", root.join("repositories.json"));
            } else {
                start.env_remove("AC_REPOSITORIES");
            }
            let output = start.output().unwrap();
            (
                output.status.success(),
                String::from_utf8_lossy(&output.stderr).into_owned(),
            )
        };
        let (started, said) = named(value, true);
        assert!(
            !started && said.contains("own login route is overridden"),
            "{said}"
        );
        assert!(!said.contains("override-secret"), "{said}");
        assert!(!said.contains(&root.display().to_string()), "{said}");
        let (_, unmapped) = named(value, false);
        assert_eq!(
            unmapped, said,
            "the default refusal precedes checkout lookup"
        );
        assert!(!stand.requested_window(), "a window was requested");
        let slots = ac(&root, &["slot", "list"]).output().unwrap();
        assert!(!String::from_utf8_lossy(&slots.stdout).contains("probe"));
        refusals.push(said);
        w.stop();
    }
    assert_eq!(refusals[0], refusals[1]);
    w.start();
    seat_loop::ready_task(&w);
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
        "an overridden default path starts nothing"
    );
    w.stop();
}

#[test]
fn a_named_openai_profile_with_a_schema_override_is_refused_before_side_effects() {
    for (label, base, layer) in [
        (
            "inherited",
            "chatgpt_base_url = \"https://schema-secret.example/v1\"\n",
            "model_provider = \"openai\"\n",
        ),
        (
            "layer",
            "model = \"m\"\n",
            "model_provider = \"openai\"\ncli_auth_credentials_store = \"keyring\"\n",
        ),
    ] {
        let mut w = Workspace::empty();
        let root = w.directory.path().to_path_buf();
        seat_loop::project(&root);
        fixture(&root);
        let stand = Overlord::start(&w, vec![]);
        fs::write(root.join("codex-home/config.toml"), base).unwrap();
        fs::write(root.join("codex-home/og.config.toml"), layer).unwrap();
        let denied = row(&root, Some("og"));
        assert_eq!(denied["recognized"], false, "{label}: {denied}");
        assert!(denied["account"].is_null(), "{label}: {denied}");
        let problem = denied["problem"].as_str().unwrap();
        assert!(
            problem.contains("authentication method other than env_key"),
            "{label}: {denied}"
        );
        assert!(!denied.to_string().contains("schema-secret"), "{label}");
        assert!(!denied.to_string().contains(&root.display().to_string()));
        let surveyed = reading(&root, Some("og"));
        assert_eq!(surveyed["profile"], "auth", "{label}: {surveyed}");
        w.start();
        seat_loop::ready_task(&w);
        fs::write(root.join("agents.json"), "[").unwrap();
        let named = |mapped: bool| {
            let mut start = ac(&root, &["worker", "start"]);
            start
                .arg(&w.store)
                .arg(&w.endpoint)
                .arg(w.credential(STARTER))
                .args(["probe", TASK, "codex", "%1"]);
            setting(&mut start, Some("og"));
            if mapped {
                start.env("AC_REPOSITORIES", root.join("repositories.json"));
            } else {
                start.env_remove("AC_REPOSITORIES");
            }
            let output = start.output().unwrap();
            (
                output.status.success(),
                String::from_utf8_lossy(&output.stderr).into_owned(),
            )
        };
        let (started, said) = named(true);
        assert!(
            !started && said.contains("authentication method other than env_key"),
            "{label}: {said}"
        );
        assert!(!said.contains("schema-secret"), "{label}: {said}");
        let (_, unmapped) = named(false);
        assert_eq!(unmapped, said, "{label}: refusal precedes checkout lookup");
        assert!(!stand.requested_window(), "{label}: window requested");
        let slots = ac(&root, &["slot", "list"]).output().unwrap();
        assert!(!String::from_utf8_lossy(&slots.stdout).contains("probe"));
        fs::write(
            root.join("agents.json"),
            json!([{"agent":"codex","account":"codex:1a40d318853e04e906f7","enabled":true}])
                .to_string(),
        )
        .unwrap();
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
            "{label}: an overridden named profile starts nothing"
        );
        w.stop();
    }
}
