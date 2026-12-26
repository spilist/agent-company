use super::*;
use std::fs;
#[path = "open_code_entry.rs"]
pub(crate) mod entry;
pub(super) fn pickup_with(cli: &str, before: impl FnOnce(&mut Workspace, &Overlord)) {
    pickup_through(cli, before, |_, _, _| {});
}
/// The free form of `opencode-go/custom`, which the fixture service sets as its pair.
const FREE: &str = "opencode/custom-free";
#[test]
fn agy_is_discovered_and_entered_by_hand() {
    pickup_with("agy", |_, _| {});
}

#[test]
fn open_code_starts_free_only_while_go_is_exhausted() {
    pickup_with("opencode", |w, stand| {
        let root = w.directory.path();
        let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
        let mut windows = go_windows();
        windows[0]["remaining"] = json!(0);
        stand.quotas(json!({"accounts":[{"id":"go:1a40d318853e04e906f7","provider":"go","updated_at":now,"windows":windows}]}));
        fs::write(root.join("free-only"), "").unwrap();
    });
}
#[test]
fn muse_uses_the_daemon_allowance_without_a_local_probe() {
    pickup_with("muse", |_, _| {});
}

pub(crate) fn install(root: &Path, stand: &Overlord, cli: &str) {
    let _ = fs::remove_file(root.join("agents.json"));
    fs::write(root.join("discovery"), "").unwrap();
    let (profile, content, provider) = match cli {
        "agy" => (
            ".gemini/google_accounts.json",
            json!({"active":"account-private"}),
            "google",
        ),
        "opencode" => (
            ".local/share/opencode/auth.json",
            json!({"opencode-go":{"key":"account-private"}}),
            "go",
        ),
        "muse" => (".config/muse/auth.json", json!({"fixture":true}), "muse"),
        _ => unreachable!(),
    };
    if cli == "opencode" {
        super::super::delivery::worker_helpers::opencode_login(root);
    } else if cli != "agy" {
        let file = root.join(profile);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, content.to_string()).unwrap();
    }
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    let bin = root.join("bin").join(cli);
    fake(&bin);
    let mut extensions =
        vec![json!({"id":cli,"kind":"agent","builtin":true,"enabled":true,"missing_requires":[]})];
    let reset = now / 1000 + 600;
    let windows = match cli {
        "agy" => {
            json!([{"label":"5h","remaining":70,"resets_at":reset},{"label":"7d","remaining":1,"resets_at":reset}])
        }
        "muse" => {
            extensions.push(json!({"id":"muse-quota","kind":"quota","builtin":true,"enabled":true,"missing_requires":[]}));
            json!([{"label":"window","remaining":70,"resets_at":reset},{"label":"weekly","remaining":1,"resets_at":reset}])
        }
        "opencode" => go_windows(),
        _ => json!([{"remaining":70}]),
    };
    finish(stand, cli, provider, now, extensions, windows);
}

/// A stand-in CLI: Muse usage, the OpenCode model list (`opencode/custom-free` and its Go form
/// unless `$HOME/models` replaces it), and otherwise a record of how it was entered.
pub(crate) fn fake(bin: &Path) {
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    let allowance = json!({"asOfMs":now,"window":{"usedPercent":2,"resetsAtMs":now+600000},"weekly":{"usedPercent":99,"resetsAtMs":now+700000}});
    crate::fixture::executable::script(
        bin,
        format!(
            r#"#!/bin/sh
if [ "$1 $2" = "login --status" ]; then
  [ "$AGY_CLI_FORCE_FILE_TOKEN_STORAGE" = "1" ] || exit 8
  printf '%s\n' 'Signed in as account-private (Google OAuth).'
elif [ "$1 $2" = "usage --json" ]; then
  echo probe >> "$HOME/checks"
  echo '{{"allowance":{allowance}}}'
elif [ "$1" = "models" ]; then
  echo "$PWD $*" >> "$HOME/model-checks"
  printf '%s' "$OPENCODE_CONFIG_CONTENT" > "$HOME/model-config"
  if [ -e "$HOME/models" ]; then
    while IFS= read -r line; do echo "$line"; done < "$HOME/models"
  else
    printf '%s\n' opencode/custom-free opencode-go/custom opencode-go/kimi-k3
  fi
else
  if [ -n "$OPENCODE_CONFIG_CONTENT" ]; then
    printf '%s' "$OPENCODE_CONFIG_CONTENT" > .worker/config
  fi
  printf '%s\n' "$HOME" "$PWD" "$@" > .worker/seen
fi
"#
        ),
    );
}

fn finish(
    stand: &Overlord,
    cli: &str,
    provider: &str,
    now: u64,
    extensions: Vec<Value>,
    windows: Value,
) {
    stand.extensions(extensions);
    let id = if cli == "muse" {
        "muse:ffbc2dfc402782325da7".to_owned()
    } else {
        format!("{provider}:1a40d318853e04e906f7")
    };
    let mut accounts = Vec::new();
    if cli == "opencode" {
        accounts.push(
            json!({"id":"go:pi","provider":"go","updated_at":now,"windows":[{"remaining":0}]}),
        );
    }
    let mut card =
        json!({"id":id,"provider":provider,"updated_at":now,"windows":windows,"gemini":cli=="agy"});
    if cli == "agy" {
        card["other_windows"] = json!([
            {"label":"7d","remaining":0,"resets_at":now / 1000 + 600},
            {"label":"5h","remaining":90,"resets_at":now / 1000 + 600}
        ]);
    }
    accounts.push(card);
    stand.quotas(json!({"accounts":accounts}));
}

fn go_windows() -> Value {
    json!([{"label":"5h","remaining":70},{"label":"7d","remaining":30},{"label":"month","remaining":50}])
}

fn try_enter(root: &Path, name: &str) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "enter", name])
        .env("AC_SLOTS", root.join("slots"))
        .env("HOME", root.join("wrong"))
        .env("PATH", "/usr/bin:/bin")
        .env("TMUX_PANE", "%5")
        .output()
        .unwrap()
}

pub(crate) fn enter(root: &Path, home: &Path, cli: &str, name: &str) {
    let tree = root.join("slots/1/tree");
    let files = tree.join(".worker");
    let login = home.join(".local/share/opencode/opencode.db");
    if cli == "opencode" {
        entry::set_go_key(&login, "another");
        entry::assert_login_refused(root, name);
        entry::set_go_key(&login, "account-private");
    }
    let output = try_enter(root, name);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let seen = fs::read_to_string(files.join("seen")).unwrap();
    if cli == "opencode" {
        // The free model is pinned, and the Go provider opens only with a known positive balance.
        let mut expected =
            json!({"model":FREE,"small_model":FREE,"enabled_providers":["opencode"]});
        if !root.join("free-only").exists() {
            expected["enabled_providers"] = json!(["opencode", "opencode-go"]);
        }
        // The pinned models were listed before the slot was claimed, standalone as the start
        // runs only for a database login.
        let checks = fs::read_to_string(home.join("model-checks")).unwrap();
        let mut listings = checks.lines();
        assert!(
            listings.all(|l| l.ends_with(" models --standalone")),
            "{checks}"
        );
        let config: Value =
            serde_json::from_slice(&fs::read(files.join("config")).unwrap()).unwrap();
        assert_eq!(config, expected);
    }
    let flags = match cli {
        "agy" => "--model\ngemini-helium-high\n--dangerously-skip-permissions\n-i".to_owned(),
        "opencode" => "--auto\n--standalone\n--prompt".to_owned(),
        "muse" => {
            assert!(!root.join("checks").exists());
            format!("--yolo\n--workspace\n{}", tree.display())
        }
        _ => unreachable!(),
    };
    assert_eq!(
        seen,
        format!(
            "{}\n{}\n{flags}\nRead the file {}/.ac/prompt.txt and do what it says.\n",
            home.display(),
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

/// An automatic start of the task, which has no checkout here, so a choice ends before its slot.
pub(super) fn probe(w: &Workspace) -> std::process::Output {
    let root = w.directory.path();
    Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "start"])
        .arg(&w.store)
        .arg(&w.endpoint)
        .arg(w.credential(STARTER))
        .args(["probe", TASK, "%1"])
        .env_clear()
        .env(
            "AC_OVERLORD",
            fs::read_to_string(root.join("overlord")).unwrap(),
        )
        .env("AC_SLOTS", root.join("slots"))
        .env("HOME", root)
        .env("PATH", root.join("bin"))
        .env("CODEX_HOME", root.join("codex-home"))
        .output()
        .unwrap()
}

#[test]
fn a_missing_pinned_model_excludes_open_code_and_never_opens_go() {
    pickup_with("opencode", |w, stand| {
        let root = w.directory.path();
        let rotation = rusqlite::Connection::open(w.store.join("worker-rotation.sqlite")).unwrap();
        rotation.execute_batch("CREATE TABLE IF NOT EXISTS cursor (id INTEGER PRIMARY KEY CHECK(id = 1), agent TEXT NOT NULL, account TEXT NOT NULL);").unwrap();
        // Start the walk after muse, so OpenCode comes first and codex only after it.
        let after_muse = || {
            rotation.execute("INSERT INTO cursor (id, agent, account) VALUES (1, 'muse', '') ON CONFLICT(id) DO UPDATE SET agent = 'muse'", []).unwrap();
        };
        let cursor = || {
            rotation
                .query_row("SELECT agent FROM cursor", [], |row| {
                    row.get::<_, String>(0)
                })
                .unwrap()
        };
        let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
        let caps = |id: &str| json!({"id":id,"kind":"agent","builtin":true,"enabled":true,"missing_requires":[]});
        stand.extensions(vec![caps("opencode"), caps("codex")]);
        stand.quotas(json!({"accounts":[
            {"id":"go:1a40d318853e04e906f7","provider":"go","updated_at":now,"windows":go_windows()},
            {"id":"codex:1a40d318853e04e906f7","provider":"codex","updated_at":now,"windows":[{"remaining":10}]}]}));
        // The listing lacks the pinned free model but offers others, Kimi among them: OpenCode is
        // excluded rather than left to pick a substitute, and nothing paid opens.
        fs::write(
            root.join("models"),
            "opencode/custom-free-2\nopencode-go/custom\nopencode-go/kimi-k3\n",
        )
        .unwrap();
        after_muse();
        let first = probe(w);
        assert!(
            String::from_utf8_lossy(&first.stderr).contains("no checkout"),
            "{}",
            String::from_utf8_lossy(&first.stderr)
        );
        assert_eq!(cursor(), "codex");
        // The listing used the start's own configuration, outside any slot.
        let config: Value =
            serde_json::from_slice(&fs::read(root.join("model-config")).unwrap()).unwrap();
        assert_eq!(
            config,
            json!({"model":FREE,"small_model":FREE,"enabled_providers":["opencode","opencode-go"]})
        );
        let checks = fs::read_to_string(root.join("model-checks")).unwrap();
        assert_eq!(checks.lines().count(), 1);
        assert!(!checks.contains("/slots/"));
        // With OpenCode alone, nothing starts and the refusal names the missing model.
        stand.extensions(vec![caps("opencode")]);
        let alone = String::from_utf8_lossy(&probe(w).stderr).into_owned();
        assert!(
            alone.contains("No enabled worker CLI")
                && alone.contains("opencode model check: model mismatch: opencode/custom-free"),
            "{alone}"
        );
        assert!(stand.posts(201).is_empty());
        fs::remove_file(root.join("models")).unwrap();
    });
}

#[test]
fn the_callers_go_login_and_path_decide_what_the_inventory_and_survey_report() {
    let w = Workspace::empty();
    let root = w.directory.path();
    let stand = Overlord::start(&w, vec![]);
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    fs::write(root.join("agents.json"), "[]").unwrap();
    install(root, &stand, "opencode");
    let read = |verb: &str, path: &Path| {
        let result = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["worker", verb])
            .env_clear()
            .env("HOME", root)
            .env("PATH", path)
            .env(
                "AC_OVERLORD",
                fs::read_to_string(root.join("overlord")).unwrap(),
            )
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let json: Value = serde_json::from_slice(&result.stdout).unwrap();
        assert!(!json.to_string().contains("private"));
        if verb == "survey" {
            json["agents"]["opencode"].clone()
        } else {
            json.as_array()
                .unwrap()
                .iter()
                .find(|r| r["agent"] == "opencode")
                .unwrap()
                .clone()
        }
    };
    let extension = |builtin: bool| json!({"id":"opencode","kind":"agent","builtin":builtin,"enabled":true,"missing_requires":[]});
    assert_eq!(read("survey", &bin)["quota"]["positive"], true);
    let row = read("list", &bin);
    for field in ["recognized", "observer", "delivery"] {
        assert_eq!(row[field], true, "{field}: {row}");
    }
    assert_eq!(read("list", root)["recognized"], false);
    stand.extensions(vec![extension(false)]);
    assert_eq!(read("list", &bin)["observer"], false);
    stand.extensions(vec![extension(true)]);
    let data = root.join(".local/share/opencode");
    let db = rusqlite::Connection::open(data.join("opencode.db")).unwrap();
    db.execute_batch(
        "DROP TABLE IF EXISTS credential;
        CREATE TABLE credential(integration_id TEXT, active INTEGER, value TEXT);
        INSERT INTO credential VALUES ('other-private',1,'{}'),('opencode-go',0,'{}');",
    )
    .unwrap();
    assert_eq!(read("survey", &bin)["profile"], "unverified");
    db.execute_batch("INSERT INTO credential VALUES ('opencode-go',1,'bad')")
        .unwrap();
    assert_eq!(read("survey", root)["profile"], "missing");
    let set = |value: Value| {
        db.execute(
            "UPDATE credential SET value=?1 WHERE active=1 AND integration_id='opencode-go'",
            [value.to_string()],
        )
        .unwrap();
    };
    for invalid in [json!({"type":"key","key":" "}), json!({"type":"other"})] {
        set(invalid);
        let invalid_read = read("survey", &bin);
        assert_eq!(invalid_read["profile"], "unverified");
        assert_eq!(invalid_read["quota"], Value::Null);
    }
    set(json!({"type":"oauth"}));
    assert_eq!(read("survey", &bin)["profile"], "go_login");
    set(json!({"type":"key","key":"different-private"}));
    let login = read("survey", &bin);
    assert_eq!(login["profile"], "recognized");
    assert_eq!(login["quota"], Value::Null);
    let _ = fs::remove_file(data.join("auth.json"));
    assert_eq!(read("survey", &bin), login);
    let listed = read("list", &bin);
    assert_eq!(listed["recognized"], true);
    assert_eq!(listed["problem"], Value::Null);
    set(json!({"type":"key","key":"account-private"}));
    assert_eq!(read("survey", &bin)["quota"]["positive"], true);
    db.execute_batch("INSERT INTO credential VALUES ('opencode-go',1,'{}')")
        .unwrap();
    assert_eq!(read("survey", &bin)["profile"], "unverified");
    fs::remove_file(data.join("opencode.db")).unwrap();
    assert_eq!(read("list", &bin)["recognized"], false);
    assert!(!w.store.join("worker-rotation.sqlite").exists());
    assert!(stand.posts(201).is_empty());
}
