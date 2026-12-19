use super::*;
use sha2::{Digest, Sha256};
use std::fs;

const KEY: &str = "fleet-gate-key";

fn gate_account() -> String {
    let digest = Sha256::digest(format!("profile\0gate\0https://gate.test/v1\0{KEY}").as_bytes());
    let mut id = "codex:".to_owned();
    for byte in &digest[..10] {
        id.push_str(&format!("{byte:02x}"));
    }
    id
}

fn vault(root: &Path, document: &str) {
    use std::io::Write;
    let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
        .env("HOME", root)
        .args(["vault", "import", "ac", "worker-codex"])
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
    assert!(child.wait().unwrap().success(), "vault import");
}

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
    let profile = "model_provider = \"gate\"\n[model_providers.gate]\nbase_url = \"https://gate.test/v1\"\nenv_key = \"GATE_KEY\"\n";
    fs::write(root.join("codex-home/work.config.toml"), profile).unwrap();
    fs::write(root.join("codex-home/alt.config.toml"), profile).unwrap();
    fs::write(root.join("codex-home/bad.config.toml"), profile).unwrap();
    vault(root, &format!("export GATE_KEY='{KEY}'\n"));
}

pub(super) fn entries(root: &Path, default: bool, work: bool, alt: bool) {
    let mut rows = Vec::new();
    if default {
        rows.push(json!({"name":"codex","agent":"codex","profile":"-","model":"model-default","account":"codex:1a40d318853e04e906f7","enabled":true}));
    }
    if work {
        rows.push(json!({"name":"codex-work","agent":"codex","profile":"work","model":"model-work","account":gate_account(),"enabled":true}));
    }
    if alt {
        rows.push(json!({"name":"codex-alt","agent":"codex","profile":"alt","account":gate_account(),"enabled":false}));
        rows.push(json!({"name":"codex-wrong","agent":"codex","profile":"bad","account":"codex:00000000000000000000","enabled":true}));
    }
    fs::write(root.join("agents.json"), Value::Array(rows).to_string()).unwrap();
}

pub(super) fn ac(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command
        .args(args)
        .env_clear()
        .env("HOME", root)
        .env("PATH", "/usr/bin:/bin")
        .env("SHELL", "/bin/sh")
        .env("CODEX_HOME", root.join("codex-home"))
        .env("AC_WORKER_PROFILE_CODEX", "work")
        .env("AC_WORKER_AGENTS", root.join("agents.json"))
        .env("AC_REPOSITORIES", root.join("repositories.json"))
        .env("AC_SLOTS", root.join("slots"))
        .env(
            "AC_OVERLORD",
            fs::read_to_string(root.join("overlord")).unwrap(),
        );
    command
}

pub(super) fn start(root: &Path, w: &Workspace, name: &str) -> std::process::Output {
    let mut command = ac(root, &["worker", "start"]);
    command
        .arg(&w.store)
        .arg(&w.endpoint)
        .arg(w.credential(STARTER))
        .args(["probe", TASK, name, "%1"]);
    command.output().unwrap()
}

fn enter(root: &Path, name: &str) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "enter", name])
        .env_clear()
        .env("AC_SLOTS", root.join("slots"))
        .env("HOME", root.join("wrong"))
        .env("PATH", "/usr/bin:/bin")
        .env("SHELL", "/bin/cat")
        .env("GATE_KEY", "wrong-key")
        .env("TMUX_PANE", "%5")
        .output()
        .unwrap()
}

fn entry_name(stand: &Overlord) -> String {
    let entered = until("named worker entry", || {
        stand.posts(200).into_iter().find(|post| {
            post["text"]
                .as_str()
                .is_some_and(|text| text.contains(" worker enter "))
        })
    });
    entered["text"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .last()
        .unwrap()
        .to_owned()
}

pub(super) fn setup() -> (Workspace, std::path::PathBuf, Overlord) {
    let w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    fixture(&root);
    let stand = Overlord::start(&w, vec![]);
    (w, root, stand)
}

#[test]
fn named_entries_require_explicit_profiles_and_keep_models_and_consent_separate() {
    let (mut w, root, stand) = setup();
    entries(&root, true, true, true);
    let listed = ac(&root, &["worker", "list"]).output().unwrap();
    assert!(listed.status.success(), "{listed:?}");
    assert!(!String::from_utf8_lossy(&listed.stdout).contains(KEY));
    let rows: Vec<Value> = serde_json::from_slice(&listed.stdout).unwrap();
    let row = |name: &str| rows.iter().find(|r| r["name"] == name).unwrap();
    assert_eq!(row("codex")["agent"], "codex");
    assert_eq!(row("codex")["model"], "model-default");
    assert!(row("codex")["route"].is_null(), "{}", row("codex"));
    assert_eq!(row("codex-work")["model"], "model-work");
    assert_eq!(row("codex-work")["route"]["profile"], "work");
    assert_eq!(row("codex-alt")["configured"], false);

    let surveyed = ac(&root, &["worker", "survey"]).output().unwrap();
    assert!(surveyed.status.success(), "{surveyed:?}");
    let text = String::from_utf8_lossy(&surveyed.stdout);
    for private in [KEY, "gate.test", "node/v24", "GATE_KEY"] {
        assert!(!text.contains(private), "{private} in {text}");
    }
    let survey: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(survey["agents"]["codex"]["configured"], false, "{survey}");
    let workers = &survey["workers"];
    assert!(workers["codex"]["route"].is_null(), "{workers}");
    assert_eq!(workers["codex"]["configured"], true);
    assert_eq!(workers["codex-work"]["configured"], true);
    assert_eq!(
        workers["codex-work"]["route"],
        json!({"profile":"work","provider":"gate","readable":false,"listed":true})
    );
    assert_eq!(workers["codex-alt"]["configured"], false);
    assert_eq!(workers["codex-alt"]["off"], true);
    assert_eq!(
        workers["codex-alt"]["route"],
        json!({"profile":"alt","provider":"gate","readable":false,"listed":false})
    );
    assert_eq!(workers["codex-wrong"]["configured"], false);
    assert_eq!(workers["codex-wrong"]["off"], false);
    assert_eq!(
        workers["codex-wrong"]["route"],
        json!({"profile":"bad","provider":"gate","readable":false,"listed":false})
    );
    assert_eq!(workers["codex"]["explicit_profile"], "-");
    assert_eq!(workers["codex-work"]["explicit_profile"], "work");
    assert_eq!(workers["muse"]["configured"], false);
    assert_eq!(workers["muse"]["off"], true);

    w.start();
    seat_loop::ready_task(&w);
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":77,"started":5,"cwd":root.join("slots/1")}),
    )]);
    let board = until("fleet survey", || {
        let view = w.show();
        let agents = view["seat"]["machines"][0]["agents"].as_array()?.clone();
        agents
            .iter()
            .any(|a| a["name"] == "codex-work" && !a["profile"].is_null())
            .then_some(agents)
    });
    let agent = |name: &str| board.iter().find(|a| a["name"] == name).unwrap();
    assert_eq!(agent("codex")["agent"], "codex");
    assert_eq!(agent("codex")["route"], Value::Null);
    assert_eq!(agent("codex")["configured"], true);
    assert_eq!(agent("codex-work")["agent"], "codex");
    assert_eq!(agent("codex-work")["availability"], "Fit");
    assert_eq!(agent("codex-alt")["availability"], "Profile not allowed");
    assert_eq!(agent("codex-alt")["off"], true);
    assert_eq!(agent("codex-wrong")["availability"], "Profile not allowed");
    assert_eq!(agent("codex-wrong")["off"], false);
    assert_eq!(agent("muse")["configured"], false);
    assert_eq!(agent("muse")["off"], true);

    let refused = start(&root, &w, "codex-alt");
    assert!(!refused.status.success(), "{refused:?}");
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("disabled"),
        "{refused:?}"
    );
    assert!(stand.posts(201).is_empty());
    w.stop();
}

#[test]
fn named_codex_profile_starts_by_name_with_its_profile_model_and_key() {
    let (mut w, root, stand) = setup();
    entries(&root, false, true, false);
    w.start();
    seat_loop::ready_task(&w);
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":77,"started":5,"cwd":root.join("slots/1")}),
    )]);
    let started = start(&root, &w, "codex-work");
    assert!(started.status.success(), "{started:?}");
    let (_, record) = super::super::delivery::worker_helpers::worker_record(&stand, TASK);
    assert_eq!(record["agent"], "codex");
    assert_eq!(record["worker"], "codex-work");
    assert_eq!(record["model"], "model-work");
    assert_eq!(record["account_binding"]["route"]["profile"], "work");
    assert!(!record.to_string().contains(KEY));
    let name = entry_name(&stand);
    fs::write(root.join("slots/1/go"), "").unwrap();
    let output = enter(&root, &name);
    assert!(output.status.success(), "{output:?}");
    let seen = fs::read_to_string(root.join("slots/1/seen")).unwrap();
    let argv: Vec<_> = seen.lines().skip(1).collect();
    let position = |needle: &str| {
        argv.iter()
            .position(|arg| *arg == needle)
            .unwrap_or_else(|| panic!("{needle} missing from {argv:?}"))
    };
    assert_eq!(argv[position("--profile") + 1], "work");
    assert_eq!(argv[position("--model") + 1], "model-work");
    let variables = fs::read_to_string(root.join("slots/1/seen.env")).unwrap();
    assert!(
        variables.lines().any(|name| name == "GATE_KEY"),
        "{variables}"
    );
    w.stop();
}

#[test]
fn default_named_codex_overrides_ambient_profile_and_model() {
    let (mut w, root, stand) = setup();
    entries(&root, true, false, false);
    w.start();
    seat_loop::ready_task(&w);
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":77,"started":5,"cwd":root.join("slots/1")}),
    )]);
    // ac() deliberately sets AC_WORKER_PROFILE_CODEX=work; the entry's explicit "-" wins.
    let started = start(&root, &w, "codex");
    assert!(started.status.success(), "{started:?}");
    let (_, record) = super::super::delivery::worker_helpers::worker_record(&stand, TASK);
    assert_eq!(record["agent"], "codex");
    assert_eq!(record["worker"], "codex");
    assert_eq!(record["model"], "model-default");
    assert!(record["account_binding"]["route"].is_null(), "{record}");
    assert_eq!(record["account_binding"]["own_sign_in_chosen"], true);
    let name = entry_name(&stand);
    fs::write(root.join("slots/1/go"), "").unwrap();
    let output = enter(&root, &name);
    assert!(output.status.success(), "{output:?}");
    let seen = fs::read_to_string(root.join("slots/1/seen")).unwrap();
    let argv: Vec<_> = seen.lines().skip(1).collect();
    assert!(argv.contains(&"model-default"), "{argv:?}");
    assert!(!argv.contains(&"--profile"), "{argv:?}");
    w.stop();
}

#[test]
fn direct_named_opencode_start_ignores_pair_environment_and_refuses_model() {
    let (mut w, root, stand) = setup();
    let bin = root.join("node/v24/bin");
    fs::write(bin.join("opencode"), AGENT).unwrap();
    fs::set_permissions(bin.join("opencode"), PermissionsExt::from_mode(0o755)).unwrap();
    let auth = root.join(".local/share/opencode");
    fs::create_dir_all(&auth).unwrap();
    fs::write(
        auth.join("auth.json"),
        r#"{"opencode-go":{"key":"opencode-test-key"}}"#,
    )
    .unwrap();
    let digest = Sha256::digest(b"opencode-test-key");
    let mut account = "go:".to_owned();
    for byte in &digest[..10] {
        account.push_str(&format!("{byte:02x}"));
    }
    fs::write(
        root.join("agents.json"),
        json!([{"name":"opencode","agent":"opencode","profile":"-","account":account,"enabled":true}])
            .to_string(),
    )
    .unwrap();
    stand.extensions(vec![
        json!({"id":"opencode","kind":"agent","builtin":true,"enabled":true,"missing_requires":[]}),
    ]);
    w.start();
    seat_loop::ready_task(&w);
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":77,"started":5,"cwd":root.join("slots/1/tree")}),
    )]);
    let mut refused = ac(&root, &["worker", "start"]);
    refused
        .arg(&w.store)
        .arg(&w.endpoint)
        .arg(w.credential(STARTER))
        .args(["probe", TASK, "opencode:opencode-go/override", "%1"])
        .env("AC_WORKER_FREE_MODEL_OPENCODE", "opencode/a-free")
        .env("AC_WORKER_MODEL_OPENCODE", "opencode-go/a");
    let refused = refused.output().unwrap();
    assert!(!refused.status.success(), "{refused:?}");
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("do not accept --model"),
        "{refused:?}"
    );
    assert!(stand.posts(201).is_empty());
    let mut started = ac(&root, &["worker", "start"]);
    started
        .arg(&w.store)
        .arg(&w.endpoint)
        .arg(w.credential(STARTER))
        .args(["probe", TASK, "opencode", "%1"])
        .env("AC_WORKER_FREE_MODEL_OPENCODE", "opencode/a-free")
        .env("AC_WORKER_MODEL_OPENCODE", "opencode-go/a");
    let started = started.output().unwrap();
    assert!(started.status.success(), "{started:?}");
    assert!(
        !String::from_utf8_lossy(&started.stderr)
            .contains("cannot receive ac messages in this start mode"),
        "standalone named OpenCode is prompt-deliverable: {started:?}"
    );
    let (_, record) = super::super::delivery::worker_helpers::worker_record(&stand, TASK);
    assert_eq!(record["agent"], "opencode");
    assert_eq!(record["worker"], "opencode");
    assert!(record["model"].is_null(), "{record}");
    assert_eq!(record["worker_profile"], "-");
    let name = entry_name(&stand);
    fs::write(root.join("slots/1/tree/go"), "").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "enter", &name])
        .env_clear()
        .env("AC_SLOTS", root.join("slots"))
        .env("HOME", root.join("wrong"))
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("SHELL", "/bin/cat")
        .env("TMUX_PANE", "%5")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let seen = fs::read_to_string(root.join("slots/1/tree/seen")).unwrap();
    let argv: Vec<_> = seen.lines().skip(1).collect();
    assert!(argv.contains(&"--standalone"), "{argv:?}");
    assert!(!argv.contains(&"--model"), "{argv:?}");
    w.stop();
}

#[test]
fn malformed_worker_config_blocks_a_logged_out_cli_before_a_window() {
    let (mut w, root, stand) = setup();
    fs::write(root.join("agents.json"), "[").unwrap();
    w.start();
    seat_loop::ready_task(&w);
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":77,"started":5,"cwd":root.join("slots/1")}),
    )]);
    let mut command = ac(&root, &["worker", "start"]);
    command
        .arg(&w.store)
        .arg(&w.endpoint)
        .arg(w.credential(STARTER))
        .args(["probe", TASK, "claude", "%1"]);
    let output = command.output().unwrap();
    assert!(!output.status.success(), "{output:?}");
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(said.contains("while parsing"), "{said}");
    assert!(!said.contains("no checkout"), "{said}");
    assert!(stand.posts(201).is_empty());
    w.stop();
}

#[test]
fn discovery_direct_opencode_start_ignores_pair_environment() {
    let (mut w, root, stand) = setup();
    let bin = root.join("node/v24/bin");
    fs::write(bin.join("opencode"), AGENT).unwrap();
    fs::set_permissions(bin.join("opencode"), PermissionsExt::from_mode(0o755)).unwrap();
    let auth = root.join(".local/share/opencode");
    fs::create_dir_all(&auth).unwrap();
    fs::write(
        auth.join("auth.json"),
        r#"{"opencode-go":{"key":"opencode-test-key"}}"#,
    )
    .unwrap();
    stand.extensions(vec![
        json!({"id":"opencode","kind":"agent","builtin":true,"enabled":true,"missing_requires":[]}),
    ]);
    w.start();
    seat_loop::ready_task(&w);
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":77,"started":5,"cwd":root.join("slots/1/tree")}),
    )]);
    let mut started = ac(&root, &["worker", "start"]);
    started
        .arg(&w.store)
        .arg(&w.endpoint)
        .arg(w.credential(STARTER))
        .args(["probe", TASK, "opencode", "%1"])
        .env_remove("AC_WORKER_AGENTS")
        .env("AC_WORKER_FREE_MODEL_OPENCODE", "opencode/a-free")
        .env("AC_WORKER_MODEL_OPENCODE", "opencode-go/a");
    let started = started.output().unwrap();
    assert!(started.status.success(), "{started:?}");
    assert!(
        !String::from_utf8_lossy(&started.stderr)
            .contains("cannot receive ac messages in this start mode"),
        "{started:?}"
    );
    let (_, record) = super::super::delivery::worker_helpers::worker_record(&stand, TASK);
    assert_eq!(record["agent"], "opencode");
    assert!(record["model"].is_null(), "{record}");
    let name = entry_name(&stand);
    fs::write(root.join("slots/1/tree/go"), "").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "enter", &name])
        .env_clear()
        .env("AC_SLOTS", root.join("slots"))
        .env("HOME", root.join("wrong"))
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("SHELL", "/bin/cat")
        .env("TMUX_PANE", "%5")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let seen = fs::read_to_string(root.join("slots/1/tree/seen")).unwrap();
    let argv: Vec<_> = seen.lines().skip(1).collect();
    assert!(argv.contains(&"--standalone"), "{argv:?}");
    assert!(!argv.contains(&"--model"), "{argv:?}");
    w.stop();
}
