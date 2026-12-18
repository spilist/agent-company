use super::*;
use serde_json::json;
use std::path::Path;

const OWN: &str = "codex:1a40d318853e04e906f7";

fn home() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".codex")).unwrap();
    std::fs::write(
        dir.path().join(".codex/auth.json"),
        json!({"tokens":{"account_id":"account-private"}}).to_string(),
    )
    .unwrap();
    dir
}

fn write(home: &Path, file: &str, text: &str) {
    std::fs::write(home.join(".codex").join(file), text).unwrap();
}

fn read(home: &Path, profile: &str) -> Result<Identity> {
    read_identity("codex", home, None, Some(profile))
}

fn problem(result: Result<Identity>) -> Option<RouteProblem> {
    result.err()?.downcast_ref::<RouteProblem>().copied()
}

#[test]
fn a_profile_that_does_not_resolve_binds_no_account() {
    let dir = home();
    let home = dir.path();
    // The sign-in alone identifies the default account, which a named profile must never borrow.
    let plain = read_identity("codex", home, None, None).unwrap();
    assert_eq!(plain.account, OWN);
    assert_eq!(problem(read(home, "og")), Some(RouteProblem::Profile));
    write(home, "config.toml", "model = \"m\"\n");
    assert_eq!(problem(read(home, "og")), Some(RouteProblem::Profile));
    write(home, "og.config.toml", "model_provider = [");
    assert_eq!(problem(read(home, "og")), Some(RouteProblem::Profile));
    write(home, "og.config.toml", "model_provider = 7\n");
    assert_eq!(problem(read(home, "og")), Some(RouteProblem::Profile));
    for name in ["../og", "-og", ".og", "o g", ""] {
        assert_eq!(
            problem(read(home, name)),
            Some(RouteProblem::Profile),
            "{name}"
        );
    }
    // Only a CLI whose registry row declares a profile argument takes one.
    std::fs::write(
        home.join(".claude.json"),
        json!({"oauthAccount":{"accountUuid":"claude-user"}}).to_string(),
    )
    .unwrap();
    assert!(read_identity("claude", home, None, Some("og")).is_err());
}

#[test]
fn a_profile_with_another_provider_is_its_own_account() {
    let dir = home();
    let home = dir.path();
    // A profile that changes only the model keeps the CLI's own sign-in and its usage reading.
    write(home, "og.config.toml", "model = \"other\"\n");
    let own = read(home, "og").unwrap();
    assert_eq!(own.account, OWN);
    assert!(own.route.as_ref().unwrap().readable);
    assert_eq!(own.route.unwrap().provider, "openai");

    let gate = "[model_providers.gate]\nbase_url = \"https://gate.test/v1\"\n";
    write(home, "config.toml", gate);
    write(home, "og.config.toml", "model_provider = \"gate\"\n");
    let layered = read(home, "og").unwrap();
    assert_ne!(layered.account, OWN);
    let route = layered.route.clone().unwrap();
    assert_eq!(
        (
            route.profile.as_str(),
            route.provider.as_str(),
            route.readable
        ),
        ("og", "gate", false)
    );
    // Codex appends trust entries to config.toml; the account follows only what bills the run.
    write(
        home,
        "config.toml",
        &format!("{gate}\n[projects.\"/slot\"]\ntrust_level = \"trusted\"\n"),
    );
    assert_eq!(read(home, "og").unwrap().account, layered.account);
    write(
        home,
        "config.toml",
        "[model_providers.gate]\nbase_url = \"https://elsewhere.test/v1\"\n",
    );
    assert_ne!(read(home, "og").unwrap().account, layered.account);

    // A provider's table is merged key by key: the profile may change one field of it.
    write(
        home,
        "og.config.toml",
        "model_provider = \"gate\"\n[model_providers.gate]\nname = \"Gate\"\n",
    );
    write(home, "config.toml", gate);
    assert_eq!(read(home, "og").unwrap().account, layered.account);

    // The legacy table names the same provider when no profile file exists, and the file wins.
    let legacy = format!("{gate}\n[profiles.og]\nmodel_provider = \"gate\"\n");
    write(home, "config.toml", &legacy);
    assert_eq!(read(home, "og").unwrap().account, layered.account);
    std::fs::remove_file(home.join(".codex/og.config.toml")).unwrap();
    assert_eq!(read(home, "og").unwrap().account, layered.account);
    write(home, "config.toml", gate);
    assert_eq!(problem(read(home, "og")), Some(RouteProblem::Profile));

    // An address override alone leaves the sign-in's own endpoint, so its reading no longer applies.
    write(home, "config.toml", "");
    write(
        home,
        "og.config.toml",
        "openai_base_url = \"http://127.0.0.1:10100/v1\"\n",
    );
    let proxied = read(home, "og").unwrap();
    assert_ne!(proxied.account, OWN);
    assert!(!proxied.route.unwrap().readable);

    // A binding follows its profile: a changed or removed profile no longer verifies.
    write(home, "config.toml", gate);
    write(home, "og.config.toml", "model_provider = \"gate\"\n");
    let binding = Binding {
        agent: "codex".into(),
        account: layered.account.clone(),
        home: home.into(),
        config: None,
        executable: None,
        path: None,
        opencode_db: false,
        route: layered.route,
        own: false,
        shell: None,
    };
    binding.verify().unwrap();
    assert!(serde_json::to_string(&binding).unwrap().contains("\"og\""));
    write(home, "og.config.toml", "model = \"other\"\n");
    assert!(
        binding.verify().is_err(),
        "the default sign-in is another account"
    );
    std::fs::remove_file(home.join(".codex/og.config.toml")).unwrap();
    assert!(binding.verify().is_err());
}

#[test]
fn the_provider_key_identifies_the_account_and_is_only_named() {
    let dir = home();
    let codex = dir.path().join(".codex");
    write(
        dir.path(),
        "og.config.toml",
        "model_provider = \"gate\"\n[model_providers.gate]\nbase_url = \"https://gate.test/v1\"\nenv_key = \"GATE_KEY\"\n",
    );
    let with = |value: Option<&str>| {
        route::resolve(&codex, "og", &|name| {
            assert_eq!(name, "GATE_KEY");
            value.map(str::to_owned)
        })
    };
    for absent in [None, Some("")] {
        let error = with(absent).err().unwrap();
        assert_eq!(
            error.downcast_ref::<RouteProblem>(),
            Some(&RouteProblem::Key)
        );
    }
    let first = with(Some("first-secret")).unwrap();
    let second = with(Some("second-secret")).unwrap();
    assert_ne!(first.billed, second.billed);
    assert_eq!(
        first.secret,
        Some(("GATE_KEY".into(), "first-secret".into()))
    );
    let recorded = serde_json::to_string(&first.route).unwrap();
    assert!(recorded.contains("GATE_KEY") && !recorded.contains("first-secret"));
    write(
        dir.path(),
        "og.config.toml",
        "model_provider = \"gate\"\n[model_providers.gate]\nenv_key = \"GATE KEY; id\"\n",
    );
    assert!(with(Some("x")).is_err(), "the variable is asked of a shell");
}

#[test]
fn a_login_shell_supplies_what_the_service_lacks() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    std::fs::write(
        home.join(".profile"),
        "echo rc noise\nexport AC_ROUTE_TEST_VALUE='from the profile'\nPATH=\"$HOME/node/v24/bin:$PATH\"\necho more noise\n",
    )
    .unwrap();
    let sh = Path::new("/bin/sh");
    // A login shell answers alike whether or not it is also asked to be interactive.
    for interactive in [false, true] {
        let ask = |name| shell::ask(sh, home, name, interactive);
        assert_eq!(
            ask("AC_ROUTE_TEST_VALUE").as_deref(),
            Some("from the profile")
        );
        assert_eq!(ask("AC_ROUTE_TEST_UNSET"), None);
    }
    let path = shell::ask(sh, home, "PATH", false).unwrap();
    assert!(path.starts_with(&format!("{}/node/v24/bin:", home.display())));
    // A CLI is found in that PATH exactly as in the service's.
    let bin = home.join("node/v24/bin");
    std::fs::create_dir_all(&bin).unwrap();
    assert_eq!(shell::executable(&path, "codex"), None);
    std::fs::write(bin.join("codex"), "").unwrap();
    assert_eq!(shell::executable(&path, "codex"), None, "not executable");
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(bin.join("codex"), PermissionsExt::from_mode(0o755)).unwrap();
    assert_eq!(shell::executable(&path, "codex"), Some(bin.join("codex")));
    // Nothing is asked of a shell that is unknown, relative, or of a name that is not a variable.
    assert_eq!(shell::ask(Path::new("/bin/cat"), home, "PATH", false), None);
    assert_eq!(shell::ask(Path::new("sh"), home, "PATH", false), None);
    assert_eq!(shell::ask(sh, home, "PATH; echo x", false), None);
}

#[test]
fn a_machine_with_profiles_must_name_the_sign_in_it_runs() {
    let dir = home();
    let (home, codex) = (dir.path(), dir.path().join(".codex"));
    let binding = |own| Binding {
        agent: "codex".into(),
        account: OWN.into(),
        home: home.into(),
        config: None,
        executable: None,
        path: None,
        opencode_db: false,
        route: None,
        own,
        shell: None,
    };
    assert!(!route::any(&codex));
    binding(false).verify().unwrap();
    // Backups and other files beside config.toml are not profiles.
    for other in [
        "config.toml",
        "config.toml.bak",
        "notes.toml",
        ".config.toml",
    ] {
        write(home, other, "model = \"m\"\n");
        assert!(!route::any(&codex), "{other}");
    }
    // Any profile file counts, whatever its name, and so does a config.toml that cannot be read.
    for profile in ["og.config.toml", "o g.config.toml"] {
        write(home, profile, "model = \"m\"\n");
        assert!(route::any(&codex), "{profile}");
        std::fs::remove_file(codex.join(profile)).unwrap();
    }
    for legacy in [
        "[profiles.og]\nmodel = \"m\"\n",
        "profile = \"og\"\n",
        "model = [",
    ] {
        write(home, "config.toml", legacy);
        assert!(route::any(&codex), "{legacy}");
    }
    // A sign-in bound before a profile appeared is not entered past it; an explicit choice is.
    let refused = binding(false).verify().unwrap_err();
    assert_eq!(
        refused.downcast_ref::<RouteProblem>(),
        Some(&RouteProblem::Unchosen)
    );
    write(home, "config.toml", "[profiles.og]\nmodel = \"m\"\n");
    binding(true).verify().unwrap();
    let recorded = serde_json::to_value(binding(true)).unwrap();
    assert_eq!(recorded["own"], true);
    assert!(
        serde_json::to_value(binding(false))
            .unwrap()
            .get("own")
            .is_none()
    );
}
