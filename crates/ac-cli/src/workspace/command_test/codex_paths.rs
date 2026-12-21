use super::*;
use sha2::{Digest, Sha256};
use std::{
    fmt::Write as _,
    fs,
    io::Write as _,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const TASK: &str = "ws-request-task";
const KEY: &str = "gate-secret-value";
const DEFAULT_ACCOUNT: &str = "codex:1a40d318853e04e906f7";
const TITLE: &str = r#"tui.terminal_title=["spinner","run-state","thread-id"]"#;
const SHEBANG: &str = concat!("#!", "/bin/sh");

#[derive(Clone, Copy)]
pub(super) enum PathKind {
    Rotation,
    Peer,
    NamedProfile,
    NamedOwn,
    NamedDefault,
}

#[derive(Clone, Copy)]
pub(super) enum Tamper {
    Auth,
    Config,
    ProfilePresence,
    ProfileAddress,
    Key,
}

pub(super) struct Row {
    pub(super) label: &'static str,
    pub(super) path: PathKind,
    pub(super) setting: Option<&'static str>,
    pub(super) profile_arg: Option<&'static str>,
    pub(super) route: Option<Value>,
    pub(super) own: bool,
    account: fn() -> String,
}

fn profile_account() -> String {
    let digest = Sha256::digest(format!("profile\0gate\0https://gate.test/v1\0{KEY}").as_bytes());
    let mut account = "codex:".to_owned();
    for byte in &digest[..10] {
        write!(account, "{byte:02x}").unwrap();
    }
    account
}

pub(super) fn default_account() -> String {
    DEFAULT_ACCOUNT.to_owned()
}

pub(super) fn rows() -> Vec<Row> {
    vec![
        Row {
            label: "automatic rotation",
            path: PathKind::Rotation,
            setting: None,
            profile_arg: None,
            route: None,
            own: false,
            account: default_account,
        },
        Row {
            label: "peer start",
            path: PathKind::Peer,
            setting: None,
            profile_arg: None,
            route: None,
            own: false,
            account: default_account,
        },
        Row {
            label: "named start with profile",
            path: PathKind::NamedProfile,
            setting: Some("og"),
            profile_arg: Some("og"),
            route: Some(
                json!({"profile":"og","provider":"gate","readable":false,"key":"GATE_KEY"}),
            ),
            own: false,
            account: profile_account,
        },
        Row {
            label: "named start with -",
            path: PathKind::NamedOwn,
            setting: Some("-"),
            profile_arg: None,
            route: None,
            own: true,
            account: default_account,
        },
        Row {
            label: "named start without setting",
            path: PathKind::NamedDefault,
            setting: None,
            profile_arg: None,
            route: None,
            own: false,
            account: default_account,
        },
    ]
}

pub(super) fn vault(root: &Path, document: &str) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
        .env("HOME", root)
        .args(["vault", "import", "ac", "worker-codex"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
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

fn starter_path(root: &Path) -> String {
    format!("{}/bin:{}/server-tools", root.display(), root.display())
}

fn tool(root: &Path, row: &Row) -> String {
    let files = root.join("slots/1/tree/.worker/.ac");
    let path = starter_path(root);
    let key = if matches!(row.path, PathKind::NamedProfile) {
        KEY
    } else {
        ""
    };
    let body = format!(
        r#"want_home='{}' want_path='{}' want_codex_home='{}' want_key='{}' want_pwd='{}' want_prompt='Read the file {}/prompt.txt and do what it says.'
{{
  [ "$HOME" = "$want_home" ] && echo home=ok || echo home=bad
  [ "$PATH" = "$want_path" ] && echo path=ok || echo path=bad
  [ "${{CODEX_HOME-}}" = "$want_codex_home" ] && echo codex_home=ok || echo codex_home=bad
  [ "${{GATE_KEY-}}" = "$want_key" ] && echo gate_key=ok || echo gate_key=bad
  [ "$(pwd)" = "$want_pwd" ] && echo pwd=ok || echo pwd=bad
  out="" sep=""
  for arg in "$@"; do
    case "$arg" in
      *prompt.txt*)
        if [ "$arg" = "$want_prompt" ]; then arg=prompt:ok; else arg=prompt:bad; fi ;;
    esac
    out="$out$sep$arg"; sep='|'
  done
  printf 'args=%s\n' "$out"
}} > seen
"#,
        root.display(),
        path,
        root.join("codex-home").display(),
        key,
        root.join("slots/1").display(),
        files.display(),
    );
    format!("{SHEBANG}\n{body}")
}

pub(super) fn fixture(root: &Path, row: &Row) {
    seat_loop::project(root);
    let bin = root.join("bin/codex");
    fs::write(&bin, tool(root, row)).unwrap();
    fs::set_permissions(&bin, PermissionsExt::from_mode(0o755)).unwrap();
    let decoy = root.join("pane-bin/codex");
    fs::create_dir_all(decoy.parent().unwrap()).unwrap();
    fs::write(&decoy, format!("{SHEBANG}\necho decoy > seen\n")).unwrap();
    fs::set_permissions(&decoy, PermissionsExt::from_mode(0o755)).unwrap();
    match row.path {
        PathKind::NamedProfile => {
            fs::write(
                root.join("codex-home/config.toml"),
                "model = \"m\"\n[model_providers.gate]\nbase_url = \"https://gate.test/v1\"\nenv_key = \"GATE_KEY\"\n",
            )
            .unwrap();
            fs::write(
                root.join("codex-home/og.config.toml"),
                "model_provider = \"gate\"\n",
            )
            .unwrap();
            fs::write(
                root.join("agents.json"),
                json!([{"agent":"codex","account":profile_account(),"enabled":true}]).to_string(),
            )
            .unwrap();
            vault(root, &format!("export GATE_KEY='{KEY}'\n"));
        }
        PathKind::NamedOwn => {
            fs::write(root.join("codex-home/config.toml"), "model = \"m\"\n").unwrap();
            fs::write(root.join("codex-home/og.config.toml"), "model = \"p\"\n").unwrap();
        }
        PathKind::Rotation | PathKind::Peer | PathKind::NamedDefault => {}
    }
}

pub(super) fn start_env(command: &mut Command, root: &Path, row: &Row) {
    command
        .env_clear()
        .env("HOME", root)
        .env("CODEX_HOME", root.join("codex-home"))
        .env("PATH", starter_path(root))
        .env("SHELL", "/bin/sh")
        .env("AC_SLOTS", root.join("slots"))
        .env("AC_SLOT_COUNT", "5")
        .env("AC_REPOSITORIES", root.join("repositories.json"))
        .env("AC_WORKER_AGENTS", root.join("agents.json"))
        .env(
            "AC_OVERLORD",
            fs::read_to_string(root.join("overlord")).unwrap(),
        );
    if let Some(value) = row.setting {
        command.env("AC_WORKER_PROFILE_CODEX", value);
    }
}

pub(super) fn enter(root: &Path, name: &str) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "enter", name])
        .env_clear()
        .env("AC_SLOTS", root.join("slots"))
        .env("HOME", root.join("pane-home"))
        .env(
            "PATH",
            format!("{}:/usr/bin:/bin", root.join("pane-bin").display()),
        )
        .env("CODEX_HOME", root.join("pane-codex"))
        .env("SHELL", "/bin/cat")
        .env("TMUX_PANE", "%5")
        .env("GATE_KEY", "wrong-key-from-pane")
        .output()
        .unwrap()
}

pub(super) fn typed_name(stand: &Overlord) -> String {
    let entry = until("typed enter", || {
        stand.posts(200).into_iter().find(|p| {
            p["text"]
                .as_str()
                .is_some_and(|s| s.contains(" worker enter "))
        })
    });
    entry["text"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .last()
        .unwrap()
        .to_owned()
}

pub(super) fn cases(row: &Row) -> Vec<(Tamper, &'static str)> {
    match row.path {
        PathKind::NamedProfile => vec![
            (Tamper::ProfileAddress, "login does not match"),
            (Tamper::Key, "login does not match"),
        ],
        PathKind::NamedOwn => vec![
            (Tamper::Auth, "login does not match"),
            (Tamper::Config, "own login route is overridden"),
        ],
        PathKind::NamedDefault => vec![
            (Tamper::Auth, "login does not match"),
            (Tamper::Config, "own login route is overridden"),
            (Tamper::ProfilePresence, "names none"),
        ],
        PathKind::Rotation | PathKind::Peer => vec![
            (Tamper::Auth, "login does not match"),
            (Tamper::Config, "own login route is overridden"),
        ],
    }
}

pub(super) enum Restore {
    File(PathBuf, Option<String>),
    Vault,
}

pub(super) fn tamper(root: &Path, tamper: Tamper) -> Restore {
    let (path, value) = match tamper {
        Tamper::Auth => (
            root.join("codex-home/auth.json"),
            Some(json!({"tokens":{"account_id":"another"}}).to_string()),
        ),
        Tamper::Config => (
            root.join("codex-home/config.toml"),
            Some("model = \"m\"\nforced_login_method = \"api\"\n".to_owned()),
        ),
        Tamper::ProfilePresence => (
            root.join("codex-home/og.config.toml"),
            Some("model = \"p\"\n".to_owned()),
        ),
        Tamper::ProfileAddress => (
            root.join("codex-home/og.config.toml"),
            Some("model_provider = \"gate\"\n[model_providers.gate]\nbase_url = \"https://else.test/v1\"\n".to_owned()),
        ),
        Tamper::Key => {
            vault(root, "export GATE_KEY='another-key'\n");
            return Restore::Vault;
        }
    };
    let original = fs::read_to_string(&path).ok();
    fs::write(&path, value.unwrap()).unwrap();
    Restore::File(path, original)
}

pub(super) fn restore(root: &Path, restore: Restore) {
    match restore {
        Restore::File(path, Some(value)) => fs::write(path, value).unwrap(),
        Restore::File(path, None) => {
            if path.exists() {
                fs::remove_file(path).unwrap();
            }
        }
        Restore::Vault => vault(root, &format!("export GATE_KEY='{KEY}'\n")),
    }
}

pub(super) fn verify_entered(root: &Path, row: &Row) {
    let seen = fs::read_to_string(root.join("slots/1/seen")).unwrap();
    let mut expected = vec![
        "--no-daemon".to_owned(),
        "--no-alt-screen".to_owned(),
        "--dangerously-bypass-approvals-and-sandbox".to_owned(),
        "-c".to_owned(),
        TITLE.to_owned(),
        "prompt:ok".to_owned(),
    ];
    if let Some(profile) = row.profile_arg {
        expected.splice(0..0, ["--profile".to_owned(), profile.to_owned()]);
    }
    let expected = format!(
        "home=ok\npath=ok\ncodex_home=ok\ngate_key=ok\npwd=ok\nargs={}\n",
        expected.join("|")
    );
    assert_eq!(seen, expected, "{}", row.label);
}

#[path = "codex_paths_test.rs"]
mod tests;
