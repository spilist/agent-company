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
    read_identity("codex", home, None, Some(profile), &test_key)
}

fn test_key(_: &Path, _: &str, _: &str) -> Option<String> {
    Some("gate-key".into())
}

fn problem(result: Result<Identity>) -> Option<RouteProblem> {
    result.err()?.downcast_ref::<RouteProblem>().copied()
}

#[test]
fn a_profile_that_does_not_resolve_binds_no_account() {
    let dir = home();
    let home = dir.path();
    let plain = read_identity("codex", home, None, None, &no_keys).unwrap();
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
    std::fs::write(
        home.join(".claude.json"),
        json!({"oauthAccount":{"accountUuid":"claude-user"}}).to_string(),
    )
    .unwrap();
    assert!(read_identity("claude", home, None, Some("og"), &no_keys).is_err());
}

#[test]
fn a_profile_with_another_provider_is_its_own_account() {
    let dir = home();
    let home = dir.path();
    write(home, "og.config.toml", "model = \"other\"\n");
    let own = read(home, "og").unwrap();
    assert_eq!(own.account, OWN);
    assert!(own.route.as_ref().unwrap().readable);
    assert_eq!(own.route.unwrap().provider, "openai");

    let gate =
        "[model_providers.gate]\nbase_url = \"https://gate.test/v1\"\nenv_key = \"GATE_KEY\"\n";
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
    write(
        home,
        "config.toml",
        &format!("{gate}\n[projects.\"/slot\"]\ntrust_level = \"trusted\"\n"),
    );
    assert_eq!(read(home, "og").unwrap().account, layered.account);
    write(
        home,
        "config.toml",
        "[model_providers.gate]\nbase_url = \"https://elsewhere.test/v1\"\nenv_key = \"GATE_KEY\"\n",
    );
    assert_ne!(read(home, "og").unwrap().account, layered.account);

    write(
        home,
        "og.config.toml",
        "model_provider = \"gate\"\n[model_providers.gate]\nname = \"Gate\"\n",
    );
    write(home, "config.toml", gate);
    assert_eq!(read(home, "og").unwrap().account, layered.account);

    let legacy = format!("{gate}\n[profiles.og]\nmodel_provider = \"gate\"\n");
    write(home, "config.toml", &legacy);
    assert_eq!(read(home, "og").unwrap().account, layered.account);
    std::fs::remove_file(home.join(".codex/og.config.toml")).unwrap();
    assert_eq!(read(home, "og").unwrap().account, layered.account);
    write(home, "config.toml", gate);
    assert_eq!(problem(read(home, "og")), Some(RouteProblem::Profile));

    write(home, "config.toml", "");
    write(
        home,
        "og.config.toml",
        "openai_base_url = \"http://127.0.0.1:10100/v1\"\n",
    );
    assert_eq!(problem(read(home, "og")), Some(RouteProblem::Auth));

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
        own_sign_in_chosen: false,
    };
    binding.verify(&test_key).unwrap();
    assert!(serde_json::to_string(&binding).unwrap().contains("\"og\""));
    write(home, "og.config.toml", "model = \"other\"\n");
    assert!(
        binding.verify(&test_key).is_err(),
        "the default sign-in is another account"
    );
    std::fs::remove_file(home.join(".codex/og.config.toml")).unwrap();
    assert!(binding.verify(&test_key).is_err());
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
        route::evaluate(&codex, Some("og"), &|name| {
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
    let recorded = serde_json::to_string(&first.route.as_ref().unwrap()).unwrap();
    assert!(recorded.contains("GATE_KEY") && !recorded.contains("first-secret"));
    write(
        dir.path(),
        "og.config.toml",
        "model_provider = \"gate\"\n[model_providers.gate]\nenv_key = \"GATE KEY; id\"\n",
    );
    assert!(
        with(Some("x")).is_err(),
        "a key variable has a variable's name"
    );
}

#[test]
fn a_profile_auth_must_be_bound_to_an_env_key() {
    let dir = home();
    let home = dir.path();
    let codex = home.join(".codex");
    let env =
        "[model_providers.gate]\nbase_url = \"https://gate.test/v1\"\nenv_key = \"GATE_KEY\"\n";
    let profile = "model_provider = \"gate\"\n";
    let rejects = |label: &str, base: &str, layer: &str| {
        std::fs::remove_file(codex.join("config.toml")).ok();
        std::fs::remove_file(codex.join("og.config.toml")).ok();
        if !base.is_empty() {
            write(home, "config.toml", base);
        }
        if !layer.is_empty() {
            write(home, "og.config.toml", layer);
        }
        let asked = std::cell::Cell::new(0);
        let error = route::evaluate(&codex, Some("og"), &|_| {
            asked.set(asked.get() + 1);
            Some("secret-value".into())
        })
        .err()
        .unwrap();
        assert_eq!(
            error.downcast_ref::<RouteProblem>(),
            Some(&RouteProblem::Auth),
            "{label}"
        );
        assert_eq!(asked.get(), 0, "{label}: lookup called");
        assert!(!error.to_string().contains("secret"));
    };
    rejects(
        "no env_key",
        "[model_providers.gate]\nbase_url = \"https://gate.test/v1\"\n",
        profile,
    );
    rejects(
        "bearer token",
        "",
        &format!("{profile}{env}experimental_bearer_token = \"secret-value\"\n"),
    );
    rejects(
        "auth command",
        "",
        &format!(
            "{profile}{env}[model_providers.gate.auth]\ncommand = \"secret-helper\"\nargs = [\"secret-value\"]\n"
        ),
    );
    rejects(
        "aws",
        "",
        &format!("{profile}{env}[model_providers.gate.aws]\nprofile = \"secret-profile\"\n"),
    );
    rejects(
        "gateway oauth",
        "",
        &format!(
            "{profile}{env}[model_providers.gate.gateway_oauth]\ntoken_url = \"https://secret.example/token\"\nclient_id = \"secret-client\"\n"
        ),
    );
    rejects(
        "requires_openai_auth",
        "",
        &format!("{profile}{env}requires_openai_auth = true\n"),
    );
    rejects(
        "credential_file",
        "",
        &format!("{profile}{env}credential_file = \"/secret/credentials.json\"\n"),
    );
    rejects(
        "query params",
        "",
        &format!("{profile}{env}query_params = {{ token = \"secret-value\" }}\n"),
    );
    rejects(
        "http headers",
        "",
        &format!("{profile}{env}http_headers = {{ Cookie = \"session=secret-value\" }}\n"),
    );
    rejects(
        "env http headers",
        "",
        &format!("{profile}{env}env_http_headers = {{ \"X-Custom-Auth\" = \"SECRET_VAR\" }}\n"),
    );
    rejects(
        "unknown field",
        "",
        &format!("{profile}{env}future_auth = \"secret-value\"\n"),
    );
    rejects(
        "openai override",
        "",
        "model_provider = \"openai\"\n[model_providers.openai]\nbase_url = \"https://gate.test/v1\"\nenv_key = \"GATE_KEY\"\n",
    );
    rejects(
        "openai base url",
        "",
        "model_provider = \"openai\"\nopenai_base_url = \"https://gate.test/v1\"\n[model_providers.openai]\nenv_key = \"GATE_KEY\"\n",
    );
    rejects(
        "forced login method",
        "",
        &format!("forced_login_method = \"api\"\n{profile}{env}"),
    );
    rejects(
        "layer key base bearer",
        "[model_providers.gate]\nbase_url = \"https://gate.test/v1\"\nexperimental_bearer_token = \"secret-value\"\n",
        &format!("{profile}[model_providers.gate]\nenv_key = \"GATE_KEY\"\n"),
    );
    rejects(
        "base key layer bearer",
        "[model_providers.gate]\nbase_url = \"https://gate.test/v1\"\nenv_key = \"GATE_KEY\"\n",
        &format!("{profile}[model_providers.gate]\nexperimental_bearer_token = \"secret-value\"\n"),
    );
    rejects(
        "legacy profile merged bearer",
        "[model_providers.gate]\nbase_url = \"https://gate.test/v1\"\nenv_key = \"GATE_KEY\"\nexperimental_bearer_token = \"secret-value\"\n[profiles.og]\nmodel_provider = \"gate\"\n",
        "",
    );
    std::fs::remove_file(codex.join("config.toml")).ok();
    std::fs::remove_file(codex.join("og.config.toml")).ok();
    write(home, "config.toml", env);
    write(home, "og.config.toml", profile);
    let first = route::evaluate(&codex, Some("og"), &|variable| {
        assert_eq!(variable, "GATE_KEY");
        Some("first-key".into())
    })
    .unwrap();
    let second = route::evaluate(&codex, Some("og"), &|_| Some("second-key".into())).unwrap();
    assert_ne!(first.billed, second.billed);
    let read = read(home, "og").unwrap();
    let binding = Binding {
        agent: "codex".into(),
        account: read.account,
        home: home.into(),
        config: None,
        executable: None,
        path: None,
        opencode_db: false,
        route: read.route,
        own_sign_in_chosen: false,
    };
    binding.verify(&test_key).unwrap();
    write(
        home,
        "og.config.toml",
        &format!("{profile}{env}experimental_bearer_token = \"secret-value\"\n"),
    );
    assert_eq!(
        binding
            .verify(&test_key)
            .unwrap_err()
            .downcast_ref::<RouteProblem>(),
        Some(&RouteProblem::Auth)
    );
}

#[test]
fn opengateway_codex_profiles_are_retired_before_key_lookup() {
    let dir = home();
    let codex = dir.path().join(".codex");
    write(
        dir.path(),
        "og.config.toml",
        "model_provider = \"gate\"\n[model_providers.gate]\nbase_url = \"https://apis.opengateway.ai/v1\"\nenv_key = \"OPENGATEWAY_API_KEY\"\n",
    );
    let looked_up = std::cell::Cell::new(false);
    let error = route::evaluate(&codex, Some("og"), &|_| {
        looked_up.set(true);
        None
    })
    .err()
    .unwrap();
    assert_eq!(
        error.downcast_ref::<RouteProblem>(),
        Some(&RouteProblem::Opengateway)
    );
    assert!(!looked_up.get());
}

#[test]
fn a_login_shell_supplies_the_path_the_service_lacks() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    std::fs::write(
        home.join(".profile"),
        "echo rc noise\nPATH=\"$HOME/node/v24/bin:$PATH\"\necho more noise\n",
    )
    .unwrap();
    let sh = Path::new("/bin/sh");
    for interactive in [false, true] {
        let path = shell::ask_path(sh, home, interactive).unwrap();
        assert!(path.starts_with(&format!("{}/node/v24/bin:", home.display())));
    }
    let path = shell::ask_path(sh, home, false).unwrap();
    let bin = home.join("node/v24/bin");
    std::fs::create_dir_all(&bin).unwrap();
    assert_eq!(shell::executable(&path, "codex"), None);
    std::fs::write(bin.join("codex"), "").unwrap();
    assert_eq!(shell::executable(&path, "codex"), None, "not executable");
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(bin.join("codex"), PermissionsExt::from_mode(0o755)).unwrap();
    assert_eq!(shell::executable(&path, "codex"), Some(bin.join("codex")));
    assert_eq!(
        shell::ask_path(Path::new("/bin/cat"), home, false),
        None,
        "an unknown shell is asked nothing"
    );
    assert_eq!(shell::ask_path(Path::new("sh"), home, false), None);
}

#[test]
fn a_binding_reads_its_key_under_its_own_home_and_agent() {
    let dir = home();
    write(
        dir.path(),
        "og.config.toml",
        "model_provider = \"gate\"\n[model_providers.gate]\nbase_url = \"https://gate.test/v1\"\nenv_key = \"GATE_KEY\"\n",
    );
    let asked = std::cell::RefCell::new(Vec::new());
    let value = std::cell::Cell::new("first");
    let keys = |home: &Path, agent: &str, variable: &str| {
        asked
            .borrow_mut()
            .push((home.to_owned(), agent.to_owned(), variable.to_owned()));
        Some(value.get().to_owned())
    };
    let read = read_identity("codex", dir.path(), None, Some("og"), &keys).unwrap();
    assert_eq!(
        asked.borrow().as_slice(),
        [(dir.path().to_owned(), "codex".into(), "GATE_KEY".into())]
    );
    let binding = Binding {
        agent: "codex".into(),
        account: read.account,
        home: dir.path().into(),
        config: None,
        executable: None,
        path: None,
        opencode_db: false,
        route: read.route,
        own_sign_in_chosen: false,
    };
    assert_eq!(
        binding.verified_provider_key(&keys).unwrap(),
        Some(("GATE_KEY".into(), "first".into()))
    );
    value.set("second");
    assert!(
        binding.verified_provider_key(&keys).is_err(),
        "another key is another account"
    );
    assert_eq!(
        problem(read_identity(
            "codex",
            dir.path(),
            None,
            Some("og"),
            &no_keys
        )),
        Some(RouteProblem::Key)
    );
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
        own_sign_in_chosen: own,
    };
    assert!(!route::any(&codex));
    binding(false).verify(&no_keys).unwrap();
    for other in [
        "config.toml",
        "config.toml.bak",
        "notes.toml",
        ".config.toml",
    ] {
        write(home, other, "model = \"m\"\n");
        assert!(!route::any(&codex), "{other}");
    }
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
    let refused = binding(false).verify(&no_keys).unwrap_err();
    assert_eq!(
        refused.downcast_ref::<RouteProblem>(),
        Some(&RouteProblem::Unchosen)
    );
    write(home, "config.toml", "[profiles.og]\nmodel = \"m\"\n");
    binding(true).verify(&no_keys).unwrap();
    let recorded = serde_json::to_value(binding(true)).unwrap();
    assert_eq!(recorded["own_sign_in_chosen"], true);
    assert!(
        serde_json::to_value(binding(false))
            .unwrap()
            .get("own_sign_in_chosen")
            .is_none()
    );
}
