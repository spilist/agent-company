use super::*;
use std::{
    fs,
    io::Write as _,
    process::{Output, Stdio},
};

const KEY: &str = "gate-secret-value";
const OWN_ACCOUNT: &str = "codex:1a40d318853e04e906f7";
const PROFILE_ACCOUNT: &str = "codex:bda037c92238e9e77cd8";
const SHEBANG: &str = concat!("#!", "/bin/sh\n");
const PEER: &str = r#"
case "$(cat)" in
  *'"op":"discover"'*)
    printf '%s' '{"act":"offers","offers":[{"task":"ws-request-task","repository":"ac"}],"held":[]}' ;;
  *)
    printf '%s' '{"act":"reserved","name":"peer-worker","task":"ws-request-task","repository":"ac","skip":[],"models":{"codex":["gpt-6.1-terra"]},"tail":""}' ;;
esac
"#;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Start {
    Rotation,
    Peer,
    Named,
}

pub(super) fn vault(root: &Path, document: &str) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
        .env("HOME", root)
        .args(["vault", "import", "ac", "worker-codex"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(document.as_bytes()).unwrap();
    drop(input);
    assert!(child.wait().unwrap().success(), "vault import");
}

fn starter_path(root: &Path) -> String {
    format!("{0}/bin:{0}/server-tools", root.display())
}

fn starter(root: &Path, setting: Option<&str>, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command
        .args(args)
        .env_clear()
        .env("HOME", root)
        .env("CODEX_HOME", root.join("codex-home"))
        .env("PATH", starter_path(root))
        .env("SHELL", "/bin/sh")
        .env("AC_SLOTS", root.join("slots"))
        .env("AC_REPOSITORIES", root.join("repositories.json"))
        .env("AC_WORKER_AGENTS", root.join("agents.json"))
        .env(
            "AC_OVERLORD",
            fs::read_to_string(root.join("overlord")).unwrap(),
        )
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(value) = setting {
        command.env("AC_WORKER_PROFILE_CODEX", value);
    }
    command
}

fn enter(root: &Path, name: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "enter", name])
        .env_clear()
        .env("AC_SLOTS", root.join("slots"))
        .env("AC_WORKER_AGENTS", root.join("agents.json"))
        .env("HOME", root.join("pane-home"))
        .env("PATH", format!("{}/pane-bin:/usr/bin:/bin", root.display()))
        .env("CODEX_HOME", root.join("pane-codex"))
        .env("SHELL", "/bin/cat")
        .env("TMUX_PANE", "%5")
        .env("GATE_KEY", "wrong-key-from-pane")
        .output()
        .unwrap()
}

fn started_and_entered(start: Start, setting: Option<&str>, change: (&str, &str, &str)) {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    let label = format!("{start:?} {setting:?}");
    let profile = setting == Some("og");
    seat_loop::project(&root);
    let codex_home = root.join("codex-home");
    if profile {
        let gate =
            "[model_providers.gate]\nbase_url = \"https://gate.test/v1\"\nenv_key = \"GATE_KEY\"\n";
        fs::write(codex_home.join("config.toml"), gate).unwrap();
        vault(&root, &format!("GATE_KEY={KEY}\n"));
        if start == Start::Rotation {
            fs::write(root.join("codex-profile"), "").unwrap();
            fs::write(
                root.join(".profile"),
                "PATH=\"$HOME/bin:$HOME/server-tools\"\n",
            )
            .unwrap();
        }
        let listed = json!([{"agent":"codex","account":PROFILE_ACCOUNT,"enabled":true}]);
        fs::write(root.join("agents.json"), listed.to_string()).unwrap();
    }
    if setting.is_some() {
        let layer = "model_provider = \"gate\"\n";
        fs::write(codex_home.join("og.config.toml"), layer).unwrap();
    }
    let shows = "printf '%s\\n' \"$HOME\" \"$PATH\" \"$CODEX_HOME\" \"key=${GATE_KEY-}\" \"$(pwd)\" \"$@\" > seen\n";
    crate::fixture::executable::script(root.join("bin/codex"), format!("{SHEBANG}{shows}"));
    fs::create_dir(root.join("pane-bin")).unwrap();
    let decoy = "echo decoy > seen\n";
    crate::fixture::executable::script(root.join("pane-bin/codex"), format!("{SHEBANG}{decoy}"));

    let stand = Overlord::start(&w, vec![]);
    w.start();
    seat_loop::ready_task(&w);
    let shell = json!({"pid":77,"started":5,"cwd":root.join("slots/1")});
    stand.set(vec![pane("%5", "shell", "", "running", shell)]);
    let child = match start {
        Start::Rotation => {
            let mut start = starter(&root, setting, &["worker", "start"]);
            start
                .arg(&w.store)
                .arg(&w.endpoint)
                .arg(w.credential(STARTER))
                .args(["probe", TASK, "%1"]);
            Some(start.spawn().unwrap())
        }
        Start::Peer => {
            let mut peer = starter(&root, setting, &["worker", "peer"]);
            peer.arg(root.join("peer-store"))
                .arg(&w.endpoint)
                .args(["%1", "--", "/bin/sh"])
                .args(["-c", PEER]);
            Some(peer.spawn().unwrap())
        }
        Start::Named => {
            let mut named = starter(&root, setting, &["worker", "start"]);
            named
                .arg(&w.store)
                .arg(&w.endpoint)
                .arg(w.credential(STARTER))
                .args(["probe", TASK, "codex", "%1"]);
            Some(named.spawn().unwrap())
        }
    };
    let typed = until("typed enter", || {
        stand.posts(200).into_iter().find_map(|post| {
            let (_, name) = post["text"].as_str()?.split_once(" worker enter ")?;
            Some(name.trim().to_owned())
        })
    });
    let created = stand.posts(201);
    assert_eq!(created.len(), 1, "{label}: {created:?}");
    let files = root.join("slots/1/tree/.worker/.ac");
    for record in [
        created[0]["record"].as_str().unwrap(),
        &fs::read_to_string(files.join("worker.json")).unwrap(),
    ] {
        assert!(!record.contains(KEY), "{label}: secret in {record}");
        let record: Value = serde_json::from_str(record).unwrap();
        assert_eq!(record["agent"], "codex", "{label}");
        let mut bound = json!({
            "agent":"codex", "account":if profile { PROFILE_ACCOUNT } else { OWN_ACCOUNT },
            "home":root, "config":codex_home, "executable":root.join("bin/codex"),
            "path":starter_path(&root), "opencode_db":false
        });
        if profile {
            bound["route"] =
                json!({"profile":"og","provider":"gate","readable":false,"key":"GATE_KEY"});
        }
        if setting == Some("-") {
            bound["own_sign_in_chosen"] = json!(true);
        }
        assert_eq!(record["account_binding"], bound, "{label}");
    }

    let (file, text, refusal) = change;
    let path = codex_home.join(file);
    let saved = fs::read(&path).ok();
    if file == "vault" {
        vault(&root, text);
    } else {
        fs::write(&path, text).unwrap();
    }
    let refused = enter(&root, &typed);
    let said = String::from_utf8_lossy(&refused.stderr);
    assert!(
        !refused.status.success() && said.contains(refusal),
        "{label}: {said}"
    );
    let status = fs::read_to_string(files.join("status")).unwrap();
    for private in [KEY, &root.display().to_string()] {
        assert!(
            !said.contains(private) && !status.contains(private),
            "{label}: {said}"
        );
    }
    assert!(!root.join("slots/1/seen").exists(), "{label}: launched");
    assert!(!files.join("entered").exists(), "{label}: marked entered");
    match saved {
        Some(bytes) => fs::write(&path, bytes).unwrap(),
        None if file == "vault" => vault(&root, &format!("GATE_KEY={KEY}\n")),
        None => fs::remove_file(&path).unwrap(),
    }
    let entered = enter(&root, &typed);
    assert!(entered.status.success(), "{label}: {entered:?}");
    let seen = fs::read_to_string(root.join("slots/1/seen")).unwrap();
    let named = if profile { "--profile\nog\n" } else { "" };
    let key = if profile { KEY } else { "" };
    let title = r#"tui.terminal_title=["spinner","run-state","thread-id"]"#;
    assert_eq!(
        seen,
        format!(
            "{home}\n{path}\n{codex}\nkey={key}\n{home}/slots/1\n{named}--model\ngpt-6.1-terra\n--no-daemon\n--no-alt-screen\n--dangerously-bypass-approvals-and-sandbox\n-c\n{title}\nRead the file {files}/prompt.txt and do what it says.\n",
            home = root.display(),
            path = starter_path(&root),
            codex = codex_home.display(),
            files = files.display(),
        ),
        "{label}"
    );
    if let Some(child) = child {
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{label}: {output:?}");
    }
    w.stop();
}

#[test]
fn every_codex_start_path_binds_and_reenters_its_effective_settings() {
    let mismatch = "login does not match";
    let another = r#"{"tokens":{"account_id":"another"}}"#;
    let forced = "forced_login_method = \"api\"\n";
    let overridden = "own login route is overridden";
    let elsewhere =
        "model_provider = \"gate\"\n[model_providers.gate]\nbase_url = \"https://else.test/v1\"\n";
    for (start, setting, change) in [
        (Start::Rotation, None, ("auth.json", another, mismatch)),
        (Start::Peer, None, ("config.toml", forced, overridden)),
        (
            Start::Rotation,
            Some("og"),
            ("vault", "GATE_KEY=another-key\n", mismatch),
        ),
        (
            Start::Named,
            Some("og"),
            ("vault", "GATE_KEY=another-key\n", mismatch),
        ),
        (
            Start::Named,
            Some("og"),
            ("og.config.toml", elsewhere, mismatch),
        ),
        (Start::Named, Some("-"), ("auth.json", another, mismatch)),
        (
            Start::Named,
            None,
            ("og.config.toml", "model = \"p\"\n", "names none"),
        ),
    ] {
        started_and_entered(start, setting, change);
    }
}
