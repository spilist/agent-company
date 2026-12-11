use super::*;
use std::fs;

#[test]
fn agy_is_discovered_and_entered_from_the_seat_tick() {
    pickup("agy", true);
}

#[test]
fn open_code_go_is_discovered_and_entered_from_the_seat_tick() {
    pickup("opencode", true);
}

#[test]
fn muse_is_discovered_and_its_usage_is_checked_once() {
    pickup("muse", true);
}

pub(super) fn install(root: &Path, stand: &Overlord, cli: &str) {
    fs::remove_file(root.join("agents.json")).unwrap();
    fs::write(root.join("discovery"), "").unwrap();
    let (profile, content, provider, builtin) = match cli {
        "agy" => (
            ".gemini/google_accounts.json",
            json!({"active":"account-private"}),
            "google",
            true,
        ),
        "opencode" => (
            ".local/share/opencode/auth.json",
            json!({"opencode-go":{"key":"account-private"}}),
            "go",
            false,
        ),
        "muse" => (
            ".config/muse/auth.json",
            json!({"fixture":true}),
            "muse",
            false,
        ),
        _ => unreachable!(),
    };
    let file = root.join(profile);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, content.to_string()).unwrap();
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    let allowance = json!({"asOfMs":now,"window":{"usedPercent":2,"resetsAtMs":now+600000},"weekly":{"usedPercent":99,"resetsAtMs":now+700000}});
    let bin = root.join("bin").join(cli);
    fs::write(
        &bin,
        format!(
            r#"#!/bin/sh
if [ "$1 $2" = "usage --json" ]; then
  echo probe >> "$HOME/checks"
  echo '{{"allowance":{allowance}}}'
else
  printf '%s\n' "$HOME" "$PWD" "$@" > .worker/seen
fi
"#
        ),
    )
    .unwrap();
    fs::set_permissions(bin, PermissionsExt::from_mode(0o755)).unwrap();
    stand.extensions(vec![
        json!({"id":cli,"kind":"agent","builtin":builtin,"enabled":true,"missing_requires":[]}),
    ]);
    let id = format!("{provider}:1a40d318853e04e906f7");
    let mut accounts = Vec::new();
    if cli == "opencode" {
        accounts.push(
            json!({"id":"go:pi","provider":"go","updated_at":now,"windows":[{"remaining":0}]}),
        );
    }
    accounts
        .push(json!({"id":id,"provider":provider,"updated_at":now,"windows":[{"remaining":70}]}));
    stand.quotas(json!({"accounts":accounts}));
}

pub(super) fn enter(root: &Path, cli: &str, name: &str) {
    let tree = root.join("slots/1/tree");
    let files = tree.join(".worker");
    let enter = || {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["worker", "enter", name])
            .env("AC_SLOTS", root.join("slots"))
            .env("HOME", root.join("wrong"))
            .env("PATH", "/usr/bin:/bin")
            .env("TMUX_PANE", "%5")
            .output()
            .unwrap()
    };
    let output = enter();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let seen = fs::read_to_string(files.join("seen")).unwrap();
    let flags = match cli {
        "agy" => "--dangerously-skip-permissions\n-i".to_owned(),
        "opencode" => "--model\nopencode-go/kimi-k3\n--auto\n--prompt".to_owned(),
        "muse" => {
            assert_eq!(fs::read_to_string(root.join("checks")).unwrap(), "probe\n");
            format!("--yolo\n--workspace\n{}", tree.display())
        }
        _ => unreachable!(),
    };
    assert_eq!(
        seen,
        format!(
            "{}\n{}\n{flags}\nRead the file {}/prompt.txt and do what it says.\n",
            root.display(),
            tree.display(),
            files.display()
        )
    );
    assert!(
        !root
            .join(".config/agent-company/worker-agents.json")
            .exists()
    );
}
