use super::codex_paths::vault;
use super::*;
use std::{fs, os::unix::fs::PermissionsExt};

const KEY: &str = "gate-secret-value";
const GATE: &str = "model_provider = \"gate\"\n[model_providers.gate]\nbase_url = \"https://gate.test/v1\"\nenv_key = \"GATE_KEY\"\n";

fn fixture(root: &Path) {
    seat_loop::project(root);
    let bin = root.join("node/v24/bin");
    fs::create_dir_all(&bin).unwrap();
    crate::fixture::executable::script(bin.join("codex"), AGENT);
    fs::write(
        root.join(".profile"),
        "echo rc noise\nPATH=\"$HOME/node/v24/bin:$HOME/server-tools\"\n",
    )
    .unwrap();
}

fn ac(root: &Path, setting: Option<&str>, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command
        .args(args)
        .env_clear()
        .env("HOME", root)
        .env("PATH", crate::serve::server_tools(root))
        .env("SHELL", "/bin/sh")
        .env("CODEX_HOME", root.join("codex-home"))
        .env("AC_WORKER_AGENTS", root.join("agents.json"))
        .env("AC_SLOTS", root.join("slots"))
        .env(
            "AC_OVERLORD",
            fs::read_to_string(root.join("overlord")).unwrap(),
        );
    if let Some(setting) = setting {
        command.env("AC_WORKER_PROFILE_CODEX", setting);
    }
    command
}

fn told(root: &Path, setting: Option<&str>) -> (Value, Value) {
    let [listed, surveyed] = ["list", "survey"].map(|view| {
        let output = ac(root, setting, &["worker", view]).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        let text = String::from_utf8(output.stdout).unwrap();
        let home = root.display().to_string();
        for private in ["secret", "gate.test", "node/v24", &home] {
            assert!(!text.contains(private), "{private} in {text}");
        }
        assert!(view == "list" || !text.contains("GATE_KEY"), "{text}");
        serde_json::from_str::<Value>(&text).unwrap()
    });
    let mut rows = listed.as_array().unwrap().iter();
    let row = rows.find(|row| row["agent"] == "codex").unwrap().clone();
    (row, surveyed["agents"]["codex"].clone())
}

fn start(w: &Workspace, setting: Option<&str>, args: &[&str]) -> Command {
    let mut start = ac(w.directory.path(), setting, &["worker", "start"]);
    start
        .arg(&w.store)
        .arg(&w.endpoint)
        .arg(w.credential(STARTER))
        .args(args);
    start
}

fn named(w: &Workspace, setting: Option<&str>, change: impl Fn(&mut Command)) -> String {
    let mut start = start(w, setting, &["probe", TASK, "codex", "%1"]);
    change(&mut start);
    let output = start.output().unwrap();
    assert!(!output.status.success());
    String::from_utf8(output.stderr).unwrap()
}

fn start_refused(
    w: &Workspace,
    stand: &Overlord,
    setting: Option<&str>,
    reason: &str,
    change: impl Fn(&mut Command),
) {
    let root = w.directory.path();
    let said = named(w, setting, &change);
    let mapped = named(w, setting, |start| {
        start.env("AC_REPOSITORIES", root.join("repositories.json"));
        change(start);
    });
    assert_eq!(said, mapped, "the checkout is looked up later");
    assert!(said.contains(reason), "{said}");
    for private in ["secret", &root.display().to_string()] {
        assert!(!said.contains(private), "{said}");
    }
    assert!(!stand.requested_window(), "{reason}: a window");
    assert!(!root.join("slots/1").exists(), "{reason}: a slot");
    assert!(!w.credential("probe").exists(), "{reason}: a session");
}

fn allow(root: &Path, account: &str, enabled: bool) {
    let entries = json!([{"agent":"codex","account":account,"enabled":enabled}]);
    fs::write(root.join("agents.json"), entries.to_string()).unwrap();
}

fn starts_nothing_by_itself(w: &Workspace, stand: &Overlord) {
    let root = w.directory.path();
    let shell = json!({"pid":77,"started":5,"cwd":root.join("slots/1")});
    stand.set(vec![pane("%5", "shell", "", "running", shell)]);
    let setting = root.join("codex-profile").exists().then_some("og");
    let output = start(w, setting, &["probe", TASK, "%1"])
        .env("AC_REPOSITORIES", root.join("repositories.json"))
        .output()
        .unwrap();
    assert!(
        !output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(stand.posts(201).is_empty());
}

#[test]
fn an_unreadable_profile_starts_only_when_this_machine_lists_its_account() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    fixture(&root);
    vault(&root, &format!("GATE_KEY={KEY}\n"));
    fs::write(root.join("codex-profile"), "").unwrap();
    let stand = Overlord::start(&w, vec![]);
    let own = "codex:1a40d318853e04e906f7";
    let kept = "model = \"m\"\ncli_auth_credentials_store = \"file\"\n";
    for (setting, config) in [(None, ""), (Some("-"), ""), (None, kept)] {
        fs::write(root.join("codex-home/config.toml"), config).unwrap();
        let (row, seen) = told(&root, setting);
        let said = json!([
            row["account"],
            row["route"],
            row["recognized"],
            seen["profile"],
            seen["configured"]
        ]);
        assert_eq!(
            said,
            json!([own, null, true, "recognized", true]),
            "{row} {seen}"
        );
    }
    fs::write(root.join("codex-home/og.config.toml"), GATE).unwrap();
    let profile = Some("og");
    let (found, unlisted) = told(&root, profile);
    assert_eq!(found["recognized"], true, "{found}");
    assert_eq!(
        found["route"],
        json!({"profile":"og","provider":"gate","readable":false,"key":"GATE_KEY"})
    );
    let account = found["account"].as_str().unwrap();
    assert_ne!(account, own);
    for line in [
        format!("GATE_KEY={KEY} # note\n"),
        format!("export GATE_KEY='{KEY}'\n"),
    ] {
        vault(&root, &line);
        assert_eq!(told(&root, profile).0["account"], account, "{line}");
    }
    let plain = told(&root, Some("-")).0;
    assert_eq!(
        json!([plain["account"], plain["route"]]),
        json!([own, null])
    );
    assert_eq!(unlisted["profile"], "recognized");
    assert_eq!(unlisted["configured"], false);
    let route =
        |listed: bool| json!({"profile":"og","provider":"gate","readable":false,"listed":listed});
    assert_eq!(unlisted["route"], route(false));

    w.start();
    seat_loop::ready_task(&w);
    let unread = "ac cannot read its usage";
    start_refused(&w, &stand, profile, unread, |_| {});
    allow(&root, "codex:other", false);
    start_refused(&w, &stand, profile, unread, |_| {});
    start_refused(&w, &stand, profile, unread, |start| {
        start.env_remove("AC_WORKER_AGENTS");
    });
    let mut discovering = start(&w, profile, &["probe", TASK, "%1"]);
    discovering.env_remove("AC_WORKER_AGENTS");
    let said = String::from_utf8(discovering.output().unwrap().stderr).unwrap();
    assert!(said.contains("No enabled worker CLI"), "{said}");
    start_refused(
        &w,
        &stand,
        profile,
        "Worker CLI is not installed",
        |start| {
            start.env_remove("SHELL");
        },
    );
    let mut listing = ac(&root, profile, &["worker", "list"]);
    let listing = listing.env_remove("SHELL").output().unwrap();
    let rows: Vec<Value> = serde_json::from_slice(&listing.stdout).unwrap();
    let codex = rows.iter().find(|r| r["agent"] == "codex").unwrap();
    assert_eq!(codex["problem"], "Worker CLI is not installed");
    fs::write(root.join("agents.json"), "[").unwrap();
    start_refused(&w, &stand, profile, "EOF", |_| {});
    let said = named(&w, Some("-"), |_| {});
    assert!(said.contains("EOF"), "{said}");

    allow(&root, own, true);
    let board = |w: &Workspace, listed: bool| {
        until("the board's reading", || {
            let view = w.show();
            let agents = view["seat"]["machines"][0]["agents"].as_array()?;
            let codex = agents.iter().find(|agent| agent["name"] == "codex")?;
            (codex["route"] == route(listed)).then(|| codex["availability"].clone())
        })
    };
    assert_eq!(board(&w, false), "Profile not allowed");
    starts_nothing_by_itself(&w, &stand);
    w.stop();
    allow(&root, account, true);
    let listed = told(&root, profile).1;
    assert_eq!(listed["route"], route(true));
    assert_eq!(listed["configured"], true);
    w.start();
    assert_eq!(board(&w, true), "Fit");
    let started = start(&w, profile, &["w5", TASK, "%1"])
        .env("AC_REPOSITORIES", root.join("repositories.json"))
        .output()
        .unwrap();
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    let (_, record) = super::super::delivery::worker_helpers::worker_record(&stand, TASK);
    assert_eq!(record["agent"], "codex");
    assert_eq!(record["account_binding"]["account"], account);
    assert_eq!(record["account_binding"]["route"], found["route"]);
    let path = record["account_binding"]["path"].as_str().unwrap();
    let bin = format!("{}/node/v24/bin:", root.display());
    assert!(path.starts_with(&bin), "{path}");
    assert!(!record.to_string().contains(KEY));
    w.stop();
}

#[test]
fn a_skipped_cli_or_a_login_ac_cannot_bind_is_named_and_never_started() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    fixture(&root);
    let stand = Overlord::start(&w, vec![]);
    w.start();
    seat_loop::ready_task(&w);
    let skip = |skip: Value, expected: u64| {
        let command = json!({"operation":"seat_loop","enabled":true,"skip":skip,"reason":"Fixture skip","expected":expected});
        w.apply(&format!("skip-{expected}"), "commander", command);
    };
    skip(json!(["codex"]), 0);
    let skipped = "codex is skipped on this machine in Settings";
    start_refused(&w, &stand, None, skipped, |_| {});
    skip(json!([]), 1);
    let codex_home = root.join("codex-home");
    fs::write(root.join(".zshenv"), format!("export GATE_KEY={KEY}\n")).unwrap();
    fs::write(codex_home.join("og.config.toml"), GATE).unwrap();
    let held = |agent, setting| {
        let mut list = ac(&root, Some(setting), &["worker", "list"]);
        let listed = list.env("GATE_KEY", KEY).output().unwrap();
        let rows: Vec<Value> = serde_json::from_slice(&listed.stdout).unwrap();
        rows.into_iter().find(|r| r["agent"] == agent).unwrap()
    };
    let other = held("claude", "-");
    let keyless = || {
        assert_eq!(told(&root, Some("og")).1["profile"], "keyless");
        let codex = held("codex", "og");
        let problem = codex["problem"].as_str().unwrap_or_default();
        assert!(
            problem.contains("ac vault import ac worker-<CLI>"),
            "{codex}"
        );
        assert_eq!(codex["recognized"], false, "{codex}");
        assert_eq!(held("claude", "og"), other, "another CLI is unchanged");
    };
    keyless();
    vault(&root, &format!("GATE_KEY={KEY}\n"));
    let keys = root.join(".config/agent-company/vault");
    let mode = |mode| fs::set_permissions(&keys, PermissionsExt::from_mode(mode)).unwrap();
    mode(0o755);
    keyless();
    mode(0o700);
    vault(&root, "OTHER=value\n");
    keyless();
    fs::remove_file(codex_home.join("og.config.toml")).unwrap();
    let secret = "experimental_bearer_token = \"secret-token\"\n[model_providers.gate.auth]\ncommand = \"secret-command\"\nargs = [\"secret-argument\"]\n";
    let direct = format!("{GATE}{secret}");
    let overridden = "own login route is overridden";
    let auth = "authentication method other than env_key";
    fs::write(root.join("agents.json"), "[").unwrap();
    for (setting, file, text, profile, problem) in [
        (None, "config.toml", &*direct, "own", overridden),
        (Some("-"), "config.toml", &direct, "own", overridden),
        (Some("og"), "og.config.toml", &direct, "auth", auth),
        (
            Some("og"),
            "og.config.toml",
            GATE,
            "keyless",
            "ac vault import ac worker-<CLI>",
        ),
        (
            Some("absent"),
            "og.config.toml",
            GATE,
            "unresolved",
            "profile was not found",
        ),
        (None, "og.config.toml", GATE, "unchosen", "names none"),
    ] {
        fs::write(codex_home.join(file), text).unwrap();
        let (listed, surveyed) = told(&root, setting);
        assert_eq!(listed["recognized"], false, "{listed}");
        assert!(
            listed["account"].is_null() && listed["route"].is_null(),
            "{listed}"
        );
        let shown = listed["problem"].as_str().unwrap();
        assert!(shown.contains(problem), "{listed}");
        assert_eq!(surveyed["profile"], profile, "{surveyed}");
        start_refused(&w, &stand, setting, problem, |start| {
            start.env("GATE_KEY", KEY);
        });
        fs::remove_file(codex_home.join(file)).unwrap();
    }
    let login = fs::read(codex_home.join("auth.json")).unwrap();
    fs::remove_file(codex_home.join("auth.json")).unwrap();
    let missing = "Cannot read the CLI account configuration";
    start_refused(&w, &stand, None, missing, |start| {
        start.env("PATH", root.join("bin"));
    });
    fs::write(codex_home.join("auth.json"), login).unwrap();
    allow(&root, "codex:1a40d318853e04e906f7", true);
    fs::write(codex_home.join("config.toml"), direct).unwrap();
    starts_nothing_by_itself(&w, &stand);
    w.stop();
}
