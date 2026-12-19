use super::{RouteProblem, route};
use std::cell::Cell;

#[test]
fn opengateway_codex_profiles_are_retired_before_key_lookup() {
    let dir = tempfile::tempdir().unwrap();
    let codex = dir.path().join(".codex");
    std::fs::create_dir(&codex).unwrap();
    std::fs::write(
        codex.join("og.config.toml"),
        "model_provider = \"gate\"\n[model_providers.gate]\nbase_url = \"HTTPS://APIS.OPENGATEWAY.AI:443/other?x=1\"\nenv_key = \"OPENGATEWAY_API_KEY\"\n",
    )
    .unwrap();
    let looked_up = Cell::new(false);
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

    std::fs::write(
        codex.join("og.config.toml"),
        "model_provider = \"gate\"\n[model_providers.gate]\nbase_url = \"https://apis.opengateway.ai./v1\"\nenv_key = \"OPENGATEWAY_API_KEY\"\n",
    )
    .unwrap();
    let looked_up = Cell::new(false);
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

    std::fs::write(
        codex.join("og.config.toml"),
        "model_provider = \"gate\"\n[model_providers.gate]\nbase_url = \"https://gateway.invalid/v1\"\nenv_key = \"OPENGATEWAY_API_KEY\"\n",
    )
    .unwrap();
    let looked_up = Cell::new(false);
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
