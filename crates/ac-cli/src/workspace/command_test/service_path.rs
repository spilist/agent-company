use super::*;
use crate::upgrade_test::fixture_link;
use std::os::unix::fs::symlink;

#[test]
fn linux_rejects_unexecutable_paths_before_changing_services() {
    let temp = tempfile::tempdir().unwrap();
    let tools = temp.path().join("tools");
    fs::create_dir(&tools).unwrap();
    fixture_link(&tools.join("uname"));
    let marker = temp.path().join("called");
    for name in ["tailscale", "systemctl", "loginctl", "install"] {
        crate::process_support::fixture(&tools.join(name), "argv-log");
    }
    for home_name in ["a'b", "a\"b"] {
        let home = temp.path().join(home_name);
        let binary = home.join(".local/bin/overlord");
        let unit = home.join(".config/systemd/user/dev.overlord.daemon.service");
        fs::create_dir_all(binary.parent().unwrap()).unwrap();
        fs::create_dir_all(unit.parent().unwrap()).unwrap();
        fs::write(&binary, "original binary").unwrap();
        fs::write(&unit, "original unit").unwrap();
        let output = Command::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../vendor/overlord/scripts/install.sh"
        ))
        .env_clear()
        .env("HOME", &home)
        .env("PATH", format!("{}:/usr/bin:/bin", tools.display()))
        .env("FIXTURE_OS", "Linux")
        .env("ARGV_LOG", &marker)
        .output()
        .unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("binary path containing quotes"));
        assert_eq!(fs::read_to_string(&binary).unwrap(), "original binary");
        assert_eq!(fs::read_to_string(&unit).unwrap(), "original unit");
        assert!(!marker.exists());
        let uninstall = Command::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../vendor/overlord/scripts/install.sh"
        ))
        .arg("--uninstall")
        .env_clear()
        .env("HOME", &home)
        .env("PATH", format!("{}:/usr/bin:/bin", tools.display()))
        .env("FIXTURE_OS", "Linux")
        .env("ARGV_LOG", &marker)
        .output()
        .unwrap();
        assert!(uninstall.status.success());
        assert!(!unit.exists());
        assert!(!binary.exists());
        assert!(marker.exists());
        fs::remove_file(&marker).unwrap();
    }
}

fn service_path(root: &Path, os: &str) -> String {
    let bin = root.join("bin");
    let installer = root.join("package/scripts/install.sh");
    let dirs = format!(
        "{}/cli & tools%v:{}/runtime",
        root.display(),
        root.display()
    );
    let path = format!("{}:/usr/bin:/bin:{dirs}", bin.display());
    let mut install = Command::new(installer);
    install
        .arg("--no-statusline")
        .env_clear()
        .env("HOME", root)
        .env("PATH", format!("{path}::relative"))
        .env("OVERLORD_HOSTS", "build test")
        .env("OVERLORD_ALLOWED_LOGINS", "demo\"ops'one")
        .env("FIXTURE_OS", os);
    let invalid = install
        .env("OVERLORD_FILE_ROOTS", "/cli & tools%v\n")
        .output()
        .unwrap();
    assert!(!invalid.status.success());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("line break"));
    let output = install
        .env("OVERLORD_FILE_ROOTS", "/cli & tools%v")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let decoded = if os == "Linux" {
        let unit =
            fs::read_to_string(root.join(".config/systemd/user/dev.overlord.daemon.service"))
                .unwrap();
        let executable = root
            .join(".local/bin/overlord")
            .display()
            .to_string()
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('%', "%%");
        assert!(unit.contains(&format!("ExecStart=\"{executable}\" daemon ")));
        assert!(unit.contains("Environment=\"OVERLORD_ALLOWED_LOGINS=demo\\\"ops'one\""));
        assert!(unit.contains("daemon --name test --listen"));
        assert!(unit.contains("Environment=\"OVERLORD_FILE_ROOTS=/cli & tools%%v\""));
        unit.split_once("Environment=\"PATH=")
            .unwrap()
            .1
            .split_once('"')
            .unwrap()
            .0
            .replace("%%", "%")
    } else {
        let plist = fs::read_to_string(root.join("Library/LaunchAgents/dev.overlord.daemon.plist"))
            .unwrap();
        let executable = root
            .join(".local/bin/overlord")
            .display()
            .to_string()
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        assert!(plist.contains(&format!("<string>{executable}</string>")));
        assert!(plist.contains("<key>OVERLORD_ALLOWED_LOGINS</key><string>demo\"ops'one</string>"));
        assert!(plist.contains("<string>--name</string><string>test</string>"));
        assert!(
            plist.contains("<key>OVERLORD_FILE_ROOTS</key><string>/cli &amp; tools%v</string>")
        );
        let path = plist
            .split_once("<key>PATH</key><string>")
            .unwrap()
            .1
            .split_once("</string>")
            .unwrap()
            .0;
        assert!(path.contains("&amp;"));
        path.replace("&amp;", "&")
    };
    assert_eq!(decoded, path);
    decoded
}

#[test]
fn supported_service_paths_install() {
    let temp = tempfile::tempdir().unwrap();
    for (name, os) in [
        ("a'b", "Darwin"),
        ("a\"b", "Darwin"),
        ("space & %v", "Linux"),
    ] {
        let root = temp.path().join(name);
        for dir in ["package/scripts", "bin", "cli & tools%v", "runtime"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        symlink(
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../vendor/overlord/scripts/install.sh"
            ),
            root.join("package/scripts/install.sh"),
        )
        .unwrap();
        symlink("/usr/bin/true", root.join("package/overlord")).unwrap();
        for name in ["uname", "hostname", "tailscale"] {
            fixture_link(&root.join("bin").join(name));
        }
        for name in ["systemctl", "loginctl", "launchctl", "plutil"] {
            crate::process_support::fixture(&root.join("bin").join(name), "unit-ok");
        }
        service_path(&root, os);
    }
}

#[test]
#[ignore = "run cargo xtask worker-observers to build the vendored daemon"]
fn installed_path_and_failed_upgrade_reach_the_machine_survey() {
    // The collector searches these installation directories outside the fixture.
    for dir in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"] {
        let cli = Path::new(dir).join("codex");
        assert!(
            !cli.is_file(),
            "Run this test in isolation without {}",
            cli.display()
        );
    }
    let w = Workspace::empty();
    let root = w.directory.path();
    let stand = Overlord::start(&w, vec![]);
    for dir in [
        "package",
        "package/scripts",
        "bin",
        "cli & tools%v",
        "runtime",
        ".codex",
    ] {
        fs::create_dir(root.join(dir)).unwrap();
    }
    // A concurrent fork can retain a writable descriptor on a freshly copied executable.
    symlink(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../vendor/overlord/scripts/install.sh"
        ),
        root.join("package/scripts/install.sh"),
    )
    .unwrap();
    for program in [
        "bin/uname",
        "bin/hostname",
        "bin/tailscale",
        "cli & tools%v/codex",
    ] {
        fixture_link(&root.join(program));
    }
    symlink("/usr/bin/true", root.join("package/overlord")).unwrap();
    for program in [
        "bin/systemctl",
        "bin/loginctl",
        "bin/launchctl",
        "bin/plutil",
        "runtime/fixture-runtime",
    ] {
        crate::process_support::fixture(&root.join(program), "unit-ok");
    }
    fs::write(
        root.join(".codex/auth.json"),
        r#"{"account_id":"test-account"}"#,
    )
    .unwrap();
    let survey = |snapshot: Value, path: Option<&Path>| {
        stand.quotas(snapshot);
        let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
        command
            .args(["worker", "survey"])
            .env_clear()
            .env("HOME", root)
            .env(
                "AC_OVERLORD",
                fs::read_to_string(root.join("overlord")).unwrap(),
            );
        if let Some(path) = path {
            command.env("PATH", path);
        }
        let out = command.output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let view: Value = serde_json::from_slice(&out.stdout).unwrap();
        view["agents"]["codex"].clone()
    };
    let cli = root.join("cli & tools%v");
    for os in ["Linux", "Darwin"] {
        let path = service_path(root, os);
        let good = refresh_with_path(root, Path::new(&path));
        let a = &good["accounts"][0];
        assert_eq!(a["windows"][0]["remaining"], 88.0);
        assert!(a["error"].is_null());
        let ready = survey(good.clone(), Some(&cli));
        assert_eq!(ready["quota"]["positive"], true);
        assert!(ready["missing_cli_at"].is_null());

        // A binary-only upgrade can keep the old minimal service environment.
        let mut failed = refresh_with_path(root, Path::new("/usr/bin:/bin"));
        let b = &failed["accounts"][0];
        assert_eq!(b["windows"], a["windows"]);
        assert_eq!(b["updated_at"], a["updated_at"]);
        assert_eq!(b["error"], "codex CLI not found by the service");
        for starter in [Some(cli.as_path()), Some(root.join("bin").as_path()), None] {
            let reading = survey(failed.clone(), starter);
            assert_eq!(reading["missing_cli_at"], failed["updated_at"]);
            assert!(reading["quota"].is_null());
        }
        let row = b.clone();
        failed["accounts"] = json!([row, row]);
        assert!(survey(failed.clone(), Some(&cli))["missing_cli_at"].is_null());
        failed["accounts"] = json!([row]);
        failed["accounts"][0]["id"] = json!("codex:other");
        assert!(survey(failed, Some(&cli))["missing_cli_at"].is_null());
    }
    // An upgrade also finds common user installations outside the original PATH.
    fs::create_dir(root.join(".npm-global")).unwrap();
    fs::rename(cli, root.join(".npm-global/bin")).unwrap();
    fs::create_dir(root.join(".n")).unwrap();
    fs::rename(root.join("runtime"), root.join(".n/bin")).unwrap();
    let recovered = refresh(root);
    assert!(recovered["accounts"][0]["error"].is_null());
    assert_eq!(recovered["accounts"][0]["windows"][0]["remaining"], 88.0);
    // Finding the program but failing to run it is a different failure.
    fs::remove_file(root.join(".n/bin/fixture-runtime")).unwrap();
    let broken = refresh(root);
    assert_eq!(broken["accounts"][0]["error"], "usage unavailable");
}
