use super::*;
use serde_json::json;
use std::cell::Cell;
use std::path::Path;

const OWN: &str = "codex:1a40d318853e04e906f7";
const GOLDEN: &str = "codex:8275847b2bbeee0eeceb";

fn home(with_auth: bool) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".codex")).unwrap();
    if with_auth {
        std::fs::write(
            dir.path().join(".codex/auth.json"),
            json!({"tokens":{"account_id":"account-private"}}).to_string(),
        )
        .unwrap();
    }
    dir
}

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, text).unwrap();
}

fn problem(result: Result<Identity>) -> Option<RouteProblem> {
    result.err()?.downcast_ref::<RouteProblem>().copied()
}

#[test]
fn every_schema_route_key_is_rejected_in_every_placement_before_auth_or_lookup() {
    assert_eq!(
        super::route_schema::SENSITIVE_KEYS,
        &[
            "model_provider",
            "model_providers",
            "openai_base_url",
            "chatgpt_base_url",
            "cli_auth_credentials_store",
            "forced_login_method",
            "forced_chatgpt_workspace_id",
            "oss_provider",
            "experimental_realtime_ws_base_url",
            "experimental_realtime_webrtc_call_base_url",
            "model_catalog_json",
        ]
    );
    let sensitive = [
        ("model_provider", "model_provider = \"gate\"\n"),
        (
            "model_providers",
            "[model_providers.openai]\nbase_url = \"https://secret.example/v1\"\n",
        ),
        (
            "openai_base_url",
            "openai_base_url = \"https://secret.example/v1\"\n",
        ),
        (
            "chatgpt_base_url",
            "chatgpt_base_url = \"https://secret.example/v1\"\n",
        ),
        (
            "cli_auth_credentials_store",
            "cli_auth_credentials_store = \"keyring\"\n",
        ),
        ("forced_login_method", "forced_login_method = \"api\"\n"),
        (
            "forced_chatgpt_workspace_id",
            "forced_chatgpt_workspace_id = \"workspace-secret\"\n",
        ),
        ("oss_provider", "oss_provider = \"ollama\"\n"),
        (
            "experimental_realtime_ws_base_url",
            "experimental_realtime_ws_base_url = \"wss://secret.example/ws\"\n",
        ),
        (
            "experimental_realtime_webrtc_call_base_url",
            "experimental_realtime_webrtc_call_base_url = \"https://secret.example/call\"\n",
        ),
        (
            "model_catalog_json",
            "model_catalog_json = \"/secret/catalog.json\"\n",
        ),
    ];
    for (key, snippet) in sensitive {
        let asked = Cell::new(0);
        let keys = |_: &Path, _: &str, _: &str| {
            asked.set(asked.get() + 1);
            Some("secret-value".to_owned())
        };
        let dir = home(false);
        let root = dir.path();
        write(&root.join(".codex/config.toml"), snippet);
        let own = read_identity("codex", root, None, None, &keys);
        assert_eq!(problem(own), Some(RouteProblem::Own), "own {key}");
        assert_eq!(asked.get(), 0, "own lookup {key}");
        let dir = home(false);
        let root = dir.path();
        write(
            &root.join(".codex/config.toml"),
            &format!("{snippet}[profiles.og]\nmodel = \"m\"\n"),
        );
        let named = read_identity("codex", root, None, Some("og"), &keys);
        let named = named.err().expect("named error");
        assert_eq!(
            named.downcast_ref::<RouteProblem>(),
            Some(&RouteProblem::Auth),
            "top named {key}"
        );
        assert_eq!(asked.get(), 0, "top named lookup {key}");
        assert!(
            !named.to_string().contains("secret"),
            "top named leak {key}"
        );
        let dir = home(false);
        let root = dir.path();
        write(&root.join(".codex/og.config.toml"), snippet);
        let layer = read_identity("codex", root, None, Some("og"), &keys);
        let layer = layer.err().expect("layer error");
        assert_eq!(
            layer.downcast_ref::<RouteProblem>(),
            Some(&RouteProblem::Auth),
            "layer named {key}"
        );
        assert_eq!(asked.get(), 0, "layer named lookup {key}");
        assert!(
            !layer.to_string().contains("secret"),
            "layer named leak {key}"
        );
    }
    let legacy_sensitive = [
        ("chatgpt_base_url", "\"https://secret.example/v1\""),
        ("model_provider", "\"gate\""),
        ("oss_provider", "\"ollama\""),
        ("model_catalog_json", "\"/secret/catalog.json\""),
    ];
    for (key, value) in legacy_sensitive {
        let dir = home(false);
        let root = dir.path();
        write(
            &root.join(".codex/config.toml"),
            &format!("[profiles.og]\n{key} = {value}\n"),
        );
        let asked = Cell::new(0);
        let keys = |_: &Path, _: &str, _: &str| {
            asked.set(asked.get() + 1);
            Some("secret-value".to_owned())
        };
        let error = read_identity("codex", root, None, Some("og"), &keys)
            .err()
            .expect("legacy error");
        assert_eq!(
            error.downcast_ref::<RouteProblem>(),
            Some(&RouteProblem::Auth),
            "legacy {key}"
        );
        assert_eq!(asked.get(), 0, "legacy lookup {key}");
        assert!(!error.to_string().contains("secret"), "legacy leak {key}");
    }
    for (key, _) in sensitive {
        if ![
            "chatgpt_base_url",
            "model_provider",
            "oss_provider",
            "model_catalog_json",
        ]
        .contains(&key)
        {
            let dir = home(false);
            let root = dir.path();
            write(
                &root.join(".codex/config.toml"),
                &format!("[profiles.og]\n{key} = \"x\"\n"),
            );
            let error = read_identity("codex", root, None, Some("og"), &no_keys)
                .err()
                .expect("legacy unsupported error");
            assert_eq!(
                error.downcast_ref::<RouteProblem>(),
                Some(&RouteProblem::Profile),
                "legacy unsupported {key}"
            );
        }
    }
}

#[test]
fn a_schema_key_or_shape_fails_closed_in_base_layer_and_legacy() {
    let rejects = [
        (
            "model_provider = 7\n",
            RouteProblem::Own,
            RouteProblem::Profile,
        ),
        (
            "model_provider = \"\"\n",
            RouteProblem::Own,
            RouteProblem::Profile,
        ),
        (
            "model_providers = \"bad\"\n",
            RouteProblem::Own,
            RouteProblem::Auth,
        ),
        (
            "profiles = \"bad\"\n",
            RouteProblem::Own,
            RouteProblem::Profile,
        ),
        (
            "cli_auth_credentials_store = 7\n",
            RouteProblem::Own,
            RouteProblem::Auth,
        ),
        (
            "forced_chatgpt_workspace_id = [\"ws\"]\n",
            RouteProblem::Own,
            RouteProblem::Auth,
        ),
        (
            "unknown_root = \"secret\"\n",
            RouteProblem::Own,
            RouteProblem::Profile,
        ),
        ("model = [\n", RouteProblem::Own, RouteProblem::Profile),
    ];
    let keys = |_: &Path, _: &str, _: &str| Some("secret-value".to_owned());
    for (text, own, named) in rejects {
        let dir = home(false);
        let root = dir.path();
        write(&root.join(".codex/config.toml"), text);
        assert_eq!(
            problem(read_identity("codex", root, None, None, &no_keys)),
            Some(own),
            "own {text}"
        );
        let dir = home(false);
        let root = dir.path();
        write(&root.join(".codex/config.toml"), text);
        write(&root.join(".codex/og.config.toml"), "model = \"m\"\n");
        assert_eq!(
            problem(read_identity("codex", root, None, Some("og"), &keys)),
            Some(named),
            "named {text}"
        );
    }
    let dir = home(false);
    let root = dir.path();
    write(
        &root.join(".codex/og.config.toml"),
        "unknown = \"secret\"\n",
    );
    assert_eq!(
        problem(read_identity("codex", root, None, Some("og"), &keys)),
        Some(RouteProblem::Profile)
    );
    let dir = home(false);
    let root = dir.path();
    write(
        &root.join(".codex/config.toml"),
        "[profiles.og]\nunknown = \"secret\"\n",
    );
    assert_eq!(
        problem(read_identity("codex", root, None, Some("og"), &keys)),
        Some(RouteProblem::Profile)
    );
    let dir = home(false);
    let root = dir.path();
    write(&root.join(".codex/og.config.toml"), "profile = \"other\"\n");
    assert_eq!(
        problem(read_identity("codex", root, None, Some("og"), &keys)),
        Some(RouteProblem::Profile)
    );
}

#[test]
fn schema_profile_and_provider_keys_keep_positive_routes_passing() {
    let allowed = "[model_providers.opengateway]\nbase_url = \"https://opengateway.example/v1\"\nenv_key = \"OTHER_GATEWAY_API_KEY\"\nname = \"Open Gateway\"\nwire_api = \"responses\"\nenv_key_instructions = \"x\"\nrequest_max_retries = 1\nstream_max_retries = 1\nstream_idle_timeout_ms = 1\nwebsocket_connect_timeout_ms = 1\nsupports_websockets = true\nsupports_standalone_web_search = true\ncapabilities = \"x\"\nmodel_catalog_url = \"https://opengateway.example/catalog\"\n";
    for layer_form in [false, true] {
        let dir = home(false);
        let root = dir.path();
        if layer_form {
            write(
                &root.join(".codex/opengateway.config.toml"),
                &format!("model_provider = \"opengateway\"\n{allowed}"),
            );
        } else {
            write(
                &root.join(".codex/config.toml"),
                &format!("{allowed}\n[profiles.opengateway]\nmodel_provider = \"opengateway\"\n"),
            );
        }
        let asked = Cell::new(0);
        let keys = |_: &Path, _: &str, variable: &str| {
            assert_eq!(variable, "OTHER_GATEWAY_API_KEY");
            asked.set(asked.get() + 1);
            Some("gateway-golden-key".to_owned())
        };
        let read = read_identity("codex", root, None, Some("opengateway"), &keys).unwrap();
        assert_eq!(read.account, GOLDEN, "layer_form={layer_form}");
        assert_eq!(asked.get(), 1);
        let route = read.route.unwrap();
        assert_eq!(route.profile, "opengateway");
        assert_eq!(route.provider, "opengateway");
        assert!(!route.readable);
        let recorded = serde_json::to_string(&route).unwrap();
        assert!(recorded.contains("OTHER_GATEWAY_API_KEY"));
        assert!(!recorded.contains("gateway-golden-key"));
    }
    let rejected = [
        ("auth", "{ command = \"secret-helper\" }"),
        ("aws", "{ profile = \"secret-profile\" }"),
        ("credential_file", "\"/secret/credentials.json\""),
        ("env_http_headers", "{ \"X-Custom-Auth\" = \"SECRET_VAR\" }"),
        ("experimental_bearer_token", "\"secret-token\""),
        (
            "gateway_oauth",
            "{ token_url = \"https://secret.example/token\" }",
        ),
        ("http_headers", "{ Cookie = \"session=secret\" }"),
        ("location", "\"secret-location\""),
        ("project_id", "\"secret-project\""),
        ("query_params", "{ token = \"secret\" }"),
        ("requires_openai_auth", "true"),
        ("usage_url", "\"https://secret.example/usage\""),
    ];
    for (field, value) in rejected {
        for layer_form in [false, true] {
            let dir = home(false);
            let root = dir.path();
            let table = format!(
                "[model_providers.opengateway]\nbase_url = \"https://opengateway.example/v1\"\nenv_key = \"OPENGATEWAY_API_KEY\"\n{field} = {value}\n"
            );
            if layer_form {
                write(
                    &root.join(".codex/opengateway.config.toml"),
                    &format!("model_provider = \"opengateway\"\n{table}"),
                );
            } else {
                write(
                    &root.join(".codex/config.toml"),
                    &format!("{table}[profiles.opengateway]\nmodel_provider = \"opengateway\"\n"),
                );
            }
            let asked = Cell::new(0);
            let keys = |_: &Path, _: &str, _: &str| {
                asked.set(asked.get() + 1);
                Some("secret-value".to_owned())
            };
            let error = read_identity("codex", root, None, Some("opengateway"), &keys)
                .err()
                .expect("provider field error");
            assert_eq!(
                error.downcast_ref::<RouteProblem>(),
                Some(&RouteProblem::Auth),
                "{field} layer={layer_form}"
            );
            assert_eq!(asked.get(), 0, "{field} lookup");
            assert!(!error.to_string().contains("secret"), "{field} leak");
        }
    }
    let dir = home(true);
    let root = dir.path();
    write(
        &root.join(".codex/config.toml"),
        "model = \"o3\"\napproval_policy = \"on-request\"\ncli_auth_credentials_store = \"file\"\n",
    );
    let plain = read_identity("codex", root, None, None, &no_keys).unwrap();
    assert_eq!(plain.account, OWN);
    assert!(plain.route.is_none());
    write(
        &root.join(".codex/config.toml"),
        "model = \"o3\"\ncli_auth_credentials_store = \"file\"\nprofile = \"other\"\n[profiles.og]\nmodel_reasoning_effort = \"high\"\n",
    );
    let named = read_identity("codex", root, None, Some("og"), &no_keys).unwrap();
    assert_eq!(named.account, OWN);
    let route = named.route.unwrap();
    assert_eq!(route.profile, "og");
    assert!(route.readable);
    write(
        &root.join(".codex/config.toml"),
        "profile = \"og\"\nmodel = \"m\"\n",
    );
    assert_eq!(
        problem(read_identity("codex", root, None, None, &no_keys)),
        Some(RouteProblem::Own)
    );
}
