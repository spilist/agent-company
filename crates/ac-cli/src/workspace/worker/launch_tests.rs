use super::*;

#[test]
fn model_is_one_argument_even_when_the_cli_has_a_default() {
    for worker in ac_agents::worker::WORKERS {
        if worker.name == "pi" {
            continue;
        }
        for value in ["first", "second model"] {
            let chosen = model(worker, Some(value)).unwrap();
            let (tree, prompt) = (Path::new("/tree"), Path::new("/prompt"));
            let start = worker.start(tree, prompt, chosen.as_deref(), Some("named"));
            assert_eq!(start.argv.iter().filter(|a| *a == "--model").count(), 1);
            assert_eq!(start.argv[2], value);
            let profile: Vec<_> = start.argv[3..5].iter().collect();
            let declared = worker.profile_arg.is_some();
            assert_eq!(profile == ["--profile", "named"], declared);
            assert_eq!(start.argv.contains(&"named".into()), declared);
        }
    }
    let opencode = ac_agents::worker::worker("opencode").unwrap();
    let named = opencode.start(Path::new("/tree"), Path::new("/prompt"), None, None);
    assert_eq!(&named.argv[1..4], ["--auto", "--standalone", "--prompt"]);
    assert!(model(opencode, Some("-x")).is_err());
    let pi = ac_agents::worker::worker("pi").unwrap();
    assert_eq!(model(pi, None).unwrap().as_deref(), Some(PI_MODEL));
    assert_eq!(
        model(pi, Some(PI_MODEL)).unwrap().as_deref(),
        Some(PI_MODEL)
    );
    assert!(model(pi, Some("another/model")).is_err());
    let start = pi.start(
        Path::new("/tree"),
        Path::new("/prompt"),
        Some(PI_MODEL),
        None,
    );
    assert_eq!(start.argv.iter().filter(|arg| *arg == "--model").count(), 1);
    assert!(
        start
            .argv
            .windows(2)
            .any(|pair| pair == ["--provider", "opengateway"])
    );
}

#[test]
fn only_the_same_model_pair_opens_and_keeps_the_complete_free_name() {
    let free = "opencode/deepseek-v4.1-flash-free";
    let go = "opencode-go/deepseek-v4.1-flash";
    let pair = Pair::parse(free, go).unwrap();
    for (free, go) in [
        ("opencode/kimi-k3-free", go),
        (free, "opencode-go/kimi-k3"),
        (free, "opencode/deepseek-v4.1-flash"),
        ("opencode-go/deepseek-v4.1-flash-free", go),
        (
            "opencode/deepseek-v4.1-flash#high-free",
            "opencode-go/deepseek-v4.1-flash#high",
        ),
        ("opencode/a/b-free", "opencode-go/a/b"),
        ("opencode/-free", "opencode-go/"),
    ] {
        assert!(Pair::parse(free, go).is_err(), "{free} {go}");
    }
    // The child fixtures use custom-free, with no version or hyphen before the suffix.
    for fallback in [false, true] {
        let config = pair.config(fallback);
        assert_eq!(config["model"], free);
        assert_eq!(config["small_model"], free);
    }
    // A record from an older release names one Go model and no pair: it is refused, not guessed.
    let old = json!({"agent":"opencode","model":"opencode-go/kimi-k3","account_binding":{"opencode_db":true}});
    assert!(begin(&old, Path::new("/tree"), Path::new("/files")).is_err());
    let mut record = json!({"agent":"opencode","model":free,"go_model":go,"go_fallback":false,
                            "account_binding":{"opencode_db":true}});
    let (start, parsed) = begin(&record, Path::new("/tree"), Path::new("/files")).unwrap();
    assert!(!start.argv.contains(&"--model".into()));
    assert_eq!(parsed.unwrap(), pair);
    record["account_binding"]["opencode_db"] = json!(false);
    record["go_fallback"] = json!(true);
    let (start, parsed) = begin(&record, Path::new("/tree"), Path::new("/files")).unwrap();
    assert_eq!(&start.argv[1..3], ["--model", free]);
    assert_eq!(parsed.unwrap(), pair);
    record["free_exhausted"] = json!(true);
    let (start, parsed) = begin(&record, Path::new("/tree"), Path::new("/files")).unwrap();
    assert_eq!(&start.argv[1..3], ["--model", free]);
    assert_eq!(parsed.unwrap(), pair);
}

#[test]
fn pi_concurrency_accepts_only_the_bounded_integer() {
    assert_eq!(validate_pi_concurrency("1").unwrap(), "1");
    assert_eq!(validate_pi_concurrency("1024").unwrap(), "1024");
    for invalid in ["", "0", "1025", "-1", "2.0", "two"] {
        assert!(validate_pi_concurrency(invalid).is_err(), "{invalid}");
    }
    assert_eq!(
        recorded_pi_concurrency(&json!({"pi_concurrency": "7"})).unwrap(),
        Some("7".into())
    );
    assert!(recorded_pi_concurrency(&json!({"pi_concurrency": 7})).is_err());
    assert_eq!(recorded_pi_concurrency(&json!({})).unwrap(), None);
}

#[cfg(unix)]
#[test]
fn pi_worker_marker_and_concurrency_reach_the_spawned_environment() {
    let mut command = std::process::Command::new("/usr/bin/env");
    command.env_clear();
    configure_pi_environment(
        &mut command,
        Some("2"),
        Path::new("/managed/pi"),
        Some(std::ffi::OsStr::new("/custom/overlord.sock")),
    );
    let output = command.output().unwrap();
    assert!(output.status.success());
    let environment = String::from_utf8(output.stdout).unwrap();
    assert!(environment.lines().any(|line| line == "AC_WORKER_PI=1"));
    assert!(
        environment
            .lines()
            .any(|line| line == "PI_HARDWARE_CURSOR=1")
    );
    assert!(
        environment
            .lines()
            .any(|line| line == "AC_WORKER_CONCURRENCY_PI=2")
    );
    assert!(environment.lines().any(|line| {
        line == "NODE_OPTIONS=--import=\"/managed/pi/extensions/ac-credential.mjs\""
    }));
    assert!(
        environment
            .lines()
            .any(|line| line == "OVERLORD_SOCK=/custom/overlord.sock")
    );
}

#[test]
fn pi_credential_uses_a_private_one_shot_socket_instead_of_a_file() {
    use std::{io::Read, os::unix::fs::PermissionsExt};

    let mut command = std::process::Command::new("/usr/bin/env");
    command.env_clear();
    let credential = configure_pi_credential(&mut command, "synthetic-key").unwrap();
    let mode = std::fs::metadata(credential.path.parent().unwrap())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o077, 0);
    assert!(command.get_envs().any(|(name, value)| {
        name == "AC_PI_CREDENTIAL_SOCKET"
            && value.and_then(|value| value.to_str()) == credential.path.to_str()
    }));
    assert!(
        command
            .get_envs()
            .all(|(name, _)| name != "OPENGATEWAY_API_KEY")
    );
    let mut stream = UnixStream::connect(&credential.path).unwrap();
    let mut key = String::new();
    stream.read_to_string(&mut key).unwrap();
    assert_eq!(key, "synthetic-key");
    let path = credential.path.clone();
    drop(credential);
    assert!(!path.exists());

    let mut abandoned = std::process::Command::new("/usr/bin/env");
    let abandoned = configure_pi_credential(&mut abandoned, "synthetic-key").unwrap();
    let path = abandoned.path.clone();
    drop(abandoned);
    assert!(!path.exists());
}

#[test]
fn pi_refuses_an_explicit_hidden_cursor_setting() {
    let root = tempfile::tempdir().unwrap();
    assert!(ensure_pi_hardware_cursor(root.path(), root.path()).is_ok());
    std::fs::write(
        root.path().join("settings.json"),
        r#"{"showHardwareCursor":false}"#,
    )
    .unwrap();
    assert!(
        ensure_pi_hardware_cursor(root.path(), root.path())
            .unwrap_err()
            .to_string()
            .contains("showHardwareCursor=false")
    );
    std::fs::write(
        root.path().join("settings.json"),
        r#"{"showHardwareCursor":true}"#,
    )
    .unwrap();
    assert!(ensure_pi_hardware_cursor(root.path(), root.path()).is_ok());
    std::fs::create_dir(root.path().join(".pi")).unwrap();
    std::fs::write(
        root.path().join(".pi/settings.json"),
        r#"{"showHardwareCursor":false}"#,
    )
    .unwrap();
    assert!(ensure_pi_hardware_cursor(root.path(), root.path()).is_err());
}

#[test]
fn prepare_turn_wires_turn_env_and_keeps_pi_key_on_the_socket() {
    use std::io::Read;
    let dir = tempfile::tempdir().unwrap();
    let binding = |agent: &str| {
        serde_json::from_value::<ac_agents::account::Binding>(json!({
            "agent": agent,
            "account": "acct",
            "home": dir.path(),
            "config": dir.path(),
        }))
        .unwrap()
    };
    let agy = super::super::admission::admit(
        "agy",
        rotation_generated::Switch::On,
        rotation_generated::Allowance::Left,
    )
    .unwrap();
    let mut agy_argv = vec!["agy".into(), "-p".into(), "LINE".into()];
    let mut agy_cmd = std::process::Command::new("/usr/bin/env");
    assert!(
        prepare_turn(&agy, &binding("agy"), None, &mut agy_argv, &mut agy_cmd)
            .unwrap()
            .is_none()
    );
    assert!(agy_cmd.get_envs().any(|(name, value)| {
        name == "AGY_CLI_FORCE_FILE_TOKEN_STORAGE" && value == Some(std::ffi::OsStr::new("1"))
    }));

    let pi = super::super::admission::admit(
        "pi",
        rotation_generated::Switch::On,
        rotation_generated::Allowance::Left,
    )
    .unwrap();
    let mut pi_argv = vec!["pi".into(), "-p".into(), "LINE".into()];
    let mut pi_cmd = std::process::Command::new("/usr/bin/env");
    let credential = prepare_turn(
        &pi,
        &binding("pi"),
        Some(("OPENGATEWAY_API_KEY".into(), "socket-secret".into())),
        &mut pi_argv,
        &mut pi_cmd,
    )
    .unwrap()
    .unwrap();
    assert_eq!(pi_argv.last().unwrap(), "LINE");
    assert!(pi_argv.iter().any(|arg| arg == "--session-dir"));
    assert!(pi_argv.iter().any(|arg| arg == "--extension"));
    assert!(pi_argv.iter().all(|arg| arg != "socket-secret"));
    assert!(
        pi_cmd
            .get_envs()
            .all(|(name, value)| name != "OPENGATEWAY_API_KEY"
                && value != Some(std::ffi::OsStr::new("socket-secret")))
    );
    assert!(pi_cmd.get_envs().any(|(name, value)| {
        name == "AC_WORKER_PI" && value == Some(std::ffi::OsStr::new("1"))
    }));
    let mut stream = UnixStream::connect(&credential.path).unwrap();
    let mut key = String::new();
    stream.read_to_string(&mut key).unwrap();
    assert_eq!(key, "socket-secret");
}
