use super::select_tests::{codex_entry, codex_fleet_fixture, fleet_caps, fleet_quotas};
use super::*;
use ac_agents::account::Binding;
use serde_json::{Value, json};
use std::fs;

#[allow(clippy::type_complexity)]
fn caps_run(
    dir: &std::path::Path,
    account: &str,
    bind: &dyn Fn(&str) -> Binding,
    caps: &dyn Fn(usize) -> Value,
    probe: &mut dyn FnMut(
        &Choice,
        &Binding,
        Option<&launch::Pair>,
    ) -> Result<std::result::Result<(), String>>,
) -> (Result<Selected>, usize, usize) {
    let store = dir.join("store");
    let _ = fs::create_dir_all(&store);
    let entry = codex_entry(dir, "codex", "work", Some("model-a"), account, true);
    let cap_calls = std::cell::Cell::new(0usize);
    let caps_closure = || {
        let n = cap_calls.get();
        cap_calls.set(n + 1);
        Ok(caps(n))
    };
    let quotas = || Ok(fleet_quotas(account, true));
    let skips = || Ok(vec![]);
    let read = || Ok(Some(vec![entry.clone()]));
    let bind = |_agent: &str, profile: Option<&str>| Ok(bind(profile.unwrap_or("-")));
    let probes = std::cell::Cell::new(0usize);
    let mut wrapping_probe = |c: &Choice, b: &Binding, p: Option<&launch::Pair>| {
        probes.set(probes.get() + 1);
        probe(c, b, p)
    };
    let result = select_prepared(
        &store,
        &caps_closure,
        &quotas,
        &skips,
        true,
        &read,
        &bind,
        &mut wrapping_probe,
    );
    (result, probes.get(), cap_calls.get())
}

#[test]
fn capability_withdrawal_during_probe_invalidates_selection() {
    let (dir, account, bind) = codex_fleet_fixture();
    let mut disabled = fleet_caps();
    disabled["extensions"][0]["enabled"] = json!(false);
    let caps = |n: usize| {
        if n == 0 {
            fleet_caps()
        } else {
            disabled.clone()
        }
    };
    let mut probe = |_c: &Choice, _b: &Binding, _p: Option<&launch::Pair>| Ok(Ok(()));
    let (result, probes, cap_calls) =
        caps_run(dir.path(), &account, &|p| bind(p), &caps, &mut probe);
    assert!(result.is_err());
    assert_eq!(probes, 1);
    assert!(cap_calls >= 2);
}

#[test]
fn deliverability_change_during_probe_retries_with_fresh_capabilities() {
    let (dir, account, bind) = codex_fleet_fixture();
    let mut undelivered = fleet_caps();
    undelivered["delivery"] = json!([]);
    let caps = |n: usize| {
        if n == 0 {
            fleet_caps()
        } else {
            undelivered.clone()
        }
    };
    let mut probe = |_c: &Choice, _b: &Binding, _p: Option<&launch::Pair>| Ok(Ok(()));
    let (result, probes, _) = caps_run(dir.path(), &account, &|p| bind(p), &caps, &mut probe);
    assert_eq!(result.unwrap().worker, "codex");
    assert_eq!(probes, 2);
}

#[test]
fn capability_change_during_failed_probe_discards_stale_rejection() {
    let (dir, account, bind) = codex_fleet_fixture();
    let mut disabled = fleet_caps();
    disabled["extensions"][0]["enabled"] = json!(false);
    let caps = |n: usize| {
        if n == 0 {
            fleet_caps()
        } else {
            disabled.clone()
        }
    };
    let mut probe =
        |_c: &Choice, _b: &Binding, _p: Option<&launch::Pair>| Ok(Err("model gone".into()));
    let (result, probes, cap_calls) =
        caps_run(dir.path(), &account, &|p| bind(p), &caps, &mut probe);
    let err = result.err().unwrap().to_string();
    assert!(!err.contains("model check"), "{err}");
    assert_eq!(probes, 1);
    assert!(cap_calls >= 3);
}

#[test]
fn unrelated_capability_payload_change_during_probe_does_not_retry() {
    let (dir, account, bind) = codex_fleet_fixture();
    let mut noisy = fleet_caps();
    noisy["voice"] = json!(true);
    let caps = |n: usize| {
        if n == 0 { fleet_caps() } else { noisy.clone() }
    };
    let mut probe = |_c: &Choice, _b: &Binding, _p: Option<&launch::Pair>| Ok(Ok(()));
    let (result, probes, _) = caps_run(dir.path(), &account, &|p| bind(p), &caps, &mut probe);
    assert_eq!(result.unwrap().worker, "codex");
    assert_eq!(probes, 1);
}
