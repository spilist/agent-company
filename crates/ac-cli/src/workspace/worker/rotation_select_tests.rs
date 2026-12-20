use super::*;
use crate::workspace::worker::roster::Entry;
use ac_agents::account::Binding;
use serde_json::{Value, json};
use std::{fs, time::UNIX_EPOCH};

pub(super) fn codex_entry(
    dir: &std::path::Path,
    name: &str,
    profile: &str,
    model: Option<&str>,
    account: &str,
    enabled: bool,
) -> Entry {
    let _ = dir;
    Entry {
        name: name.into(),
        agent: "codex".into(),
        profile: Some(profile.into()),
        model: model.map(str::to_owned),
        account: account.to_owned(),
        enabled,
        explicit_name: true,
    }
}

fn codex_account(native: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(native.as_bytes());
    let mut account = "codex:".to_owned();
    for byte in &digest[..10] {
        account.push_str(&format!("{byte:02x}"));
    }
    account
}

pub(super) fn codex_fleet_fixture() -> (
    tempfile::TempDir,
    String,
    impl Fn(&str) -> ac_agents::account::Binding,
) {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("codex-home");
    fs::create_dir_all(&config).unwrap();
    fs::write(config.join("work.config.toml"), "").unwrap();
    fs::write(config.join("alt.config.toml"), "").unwrap();
    fs::write(
        config.join("auth.json"),
        json!({"tokens":{"account_id":"account-private"}}).to_string(),
    )
    .unwrap();
    let account = codex_account("account-private");
    let root = dir.path().to_path_buf();
    let bind = move |profile: &str| -> ac_agents::account::Binding {
        let auth: Value =
            serde_json::from_slice(&fs::read(root.join("codex-home/auth.json")).unwrap()).unwrap();
        let account = codex_account(auth["tokens"]["account_id"].as_str().unwrap());
        serde_json::from_value(json!({
            "agent":"codex",
            "account": account,
            "home": root,
            "config": root.join("codex-home"),
            "executable": root.join("bin/codex"),
            "path": "/usr/bin:/bin",
            "route": {"profile": profile, "provider": "openai", "readable": true}
        }))
        .unwrap()
    };
    (dir, account, bind)
}

pub(super) fn fleet_caps() -> Value {
    json!({"extensions":[{"id":"codex","kind":"agent","builtin":true,"enabled":true,"missing_requires":[]}]})
}

pub(super) fn fleet_quotas(account: &str, positive: bool) -> Value {
    let now = UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    json!({"accounts":[{"id":account,"provider":"codex","updated_at":now,"windows":[{"remaining": if positive { 10 } else { 0 }},]}]})
}

#[allow(clippy::type_complexity)]
fn run_prepared(
    dir: &std::path::Path,
    reads: impl Fn(usize) -> Option<Vec<Entry>>,
    quotas: impl Fn(usize) -> Value,
    bind: &dyn Fn(&str) -> ac_agents::account::Binding,
    probe: &mut dyn FnMut(
        &Choice,
        &Binding,
        Option<&launch::Pair>,
    ) -> Result<std::result::Result<(), String>>,
) -> Result<Selected> {
    let calls = std::cell::Cell::new(0);
    let qcalls = std::cell::Cell::new(0);
    let read = || {
        let n = calls.get();
        calls.set(n + 1);
        Ok(reads(n))
    };
    let quotas = || {
        let n = qcalls.get();
        qcalls.set(n + 1);
        Ok(quotas(n))
    };
    let skips = || Ok(vec![]);
    let caps = || Ok(fleet_caps());
    let bind = |_agent: &str, profile: Option<&str>| Ok(bind(profile.unwrap_or("-")));
    select_prepared(dir, &caps, &quotas, &skips, true, &read, &bind, probe)
}

#[test]
fn selection_reselects_profile_model_account_enable_and_name_changes_during_choice() {
    let (dir, account, bind) = codex_fleet_fixture();
    let store = dir.path().join("store");
    fs::create_dir_all(&store).unwrap();
    let mut probe = |_c: &Choice, _b: &Binding, _p: Option<&launch::Pair>| Ok(Ok(()));
    let first = codex_entry(dir.path(), "codex", "work", Some("model-a"), &account, true);
    let second = codex_entry(dir.path(), "codex", "alt", Some("model-b"), &account, true);
    let selected = run_prepared(
        &store,
        |n| {
            Some(vec![if n == 0 {
                first.clone()
            } else {
                second.clone()
            }])
        },
        |_| fleet_quotas(&account, true),
        &bind,
        &mut probe,
    )
    .unwrap();
    assert_eq!(selected.binding.route().unwrap().profile, "alt");
    assert_eq!(selected.model.as_deref(), Some("model-b"));
    assert_eq!(selected.profile.as_deref(), Some("alt"));

    let model_a = codex_entry(dir.path(), "codex", "work", Some("model-a"), &account, true);
    let model_b = codex_entry(dir.path(), "codex", "work", Some("model-b"), &account, true);
    let selected = run_prepared(
        &store,
        |n| {
            Some(vec![if n == 0 {
                model_a.clone()
            } else {
                model_b.clone()
            }])
        },
        |_| fleet_quotas(&account, true),
        &bind,
        &mut probe,
    )
    .unwrap();
    assert_eq!(selected.model.as_deref(), Some("model-b"));

    let disabled = codex_entry(
        dir.path(),
        "codex",
        "work",
        Some("model-a"),
        &account,
        false,
    );
    let enabled = codex_entry(dir.path(), "codex", "work", Some("model-a"), &account, true);
    let selected = run_prepared(
        &store,
        |n| {
            Some(vec![if n == 0 {
                disabled.clone()
            } else {
                enabled.clone()
            }])
        },
        |_| fleet_quotas(&account, true),
        &bind,
        &mut probe,
    )
    .unwrap();
    assert_eq!(selected.worker, "codex");

    let old = codex_entry(
        dir.path(),
        "old-name",
        "work",
        Some("model-a"),
        &account,
        true,
    );
    let new = codex_entry(
        dir.path(),
        "new-name",
        "work",
        Some("model-a"),
        &account,
        true,
    );
    let selected = run_prepared(
        &store,
        |n| Some(vec![if n == 0 { old.clone() } else { new.clone() }]),
        |_| fleet_quotas(&account, true),
        &bind,
        &mut probe,
    )
    .unwrap();
    assert_eq!(selected.worker, "new-name");

    let single = codex_entry(dir.path(), "codex", "work", Some("model-a"), &account, true);
    let changed_account = codex_account("account-private-2");
    let auth_path = dir.path().join("codex-home/auth.json");
    let acalls = std::cell::Cell::new(0usize);
    let read = || {
        let n = acalls.get();
        acalls.set(n + 1);
        if n == 0 {
            Ok(Some(vec![single.clone()]))
        } else {
            fs::write(
                &auth_path,
                json!({"tokens":{"account_id":"account-private-2"}}).to_string(),
            )
            .unwrap();
            Ok(Some(vec![codex_entry(
                dir.path(),
                "codex",
                "work",
                Some("model-a"),
                &changed_account,
                true,
            )]))
        }
    };
    let quotas = || Ok(fleet_quotas(&changed_account, true));
    let skips = || Ok(vec![]);
    let caps = || Ok(fleet_caps());
    let bind = |_agent: &str, profile: Option<&str>| Ok(bind(profile.unwrap_or("-")));
    let selected = select_prepared(
        &store, &caps, &quotas, &skips, true, &read, &bind, &mut probe,
    )
    .unwrap();
    assert_eq!(selected.binding.account(), changed_account);
}

#[test]
fn selection_revalidates_quota_decision_and_rolls_back_cursor() {
    let (dir, account, bind) = codex_fleet_fixture();
    let store = dir.path().join("store");
    fs::create_dir_all(&store).unwrap();
    let entry = codex_entry(dir.path(), "codex", "work", Some("model-a"), &account, true);
    let mut probe = |_c: &Choice, _b: &Binding, _p: Option<&launch::Pair>| Ok(Ok(()));
    let result = run_prepared(
        &store,
        |_| Some(vec![entry.clone()]),
        |n| fleet_quotas(&account, n == 0),
        &bind,
        &mut probe,
    );
    assert!(result.is_err());
    let conn = rusqlite::Connection::open(store.join("worker-rotation.sqlite")).unwrap();
    let count: i64 = conn
        .query_row("SELECT count(*) FROM cursor", [], |r| r.get(0))
        .unwrap_or(0);
    assert_eq!(count, 0);
}

#[test]
fn selection_bounds_repeated_roster_mutation_and_retries_after_changed_probe_context() {
    let (dir, account, bind) = codex_fleet_fixture();
    let store = dir.path().join("store");
    fs::create_dir_all(&store).unwrap();
    let a = codex_entry(dir.path(), "codex", "work", Some("model-a"), &account, true);
    let b = codex_entry(dir.path(), "codex", "alt", Some("model-b"), &account, true);
    let mut probe = |_c: &Choice, _b: &Binding, _p: Option<&launch::Pair>| Ok(Ok(()));
    let calls = std::cell::Cell::new(0usize);
    let selected = run_prepared(
        &store,
        |_| {
            let n = calls.get();
            calls.set(n + 1);
            Some(vec![if n.is_multiple_of(2) {
                a.clone()
            } else {
                b.clone()
            }])
        },
        |_| fleet_quotas(&account, true),
        &bind,
        &mut probe,
    );
    assert!(selected.is_err());

    let probe_calls = std::cell::Cell::new(0usize);
    let acalls = std::cell::Cell::new(0usize);
    let mut probe = |_c: &Choice,
                     _b: &Binding,
                     _p: Option<&launch::Pair>|
     -> Result<std::result::Result<(), String>> {
        let n = probe_calls.get();
        probe_calls.set(n + 1);
        Ok(if n == 0 {
            Err("old probe failed".into())
        } else {
            Ok(())
        })
    };
    let selected = run_prepared(
        &store,
        |_| {
            let n = acalls.get();
            acalls.set(n + 1);
            Some(vec![if n < 2 { a.clone() } else { b.clone() }])
        },
        |_| fleet_quotas(&account, true),
        &bind,
        &mut probe,
    )
    .unwrap();
    assert_eq!(selected.binding.route().unwrap().profile, "alt");
    assert_eq!(selected.model.as_deref(), Some("model-b"));
}

#[test]
fn cursor_restore_does_not_clobber_a_concurrent_advance() {
    let (dir, account, _bind) = codex_fleet_fixture();
    let store = dir.path().join("store");
    fs::create_dir_all(&store).unwrap();
    let path = dir.path().join("agents.json");
    let a = codex_entry(dir.path(), "codex", "work", Some("model-a"), &account, true);
    fs::write(
        &path,
        json!([{"name":"codex","agent":"codex","profile":"work","model":"model-a","account":account,"enabled":true}]).to_string(),
    )
    .unwrap();
    let read = || configured(&path);
    let skips = || Ok(vec![]);
    let quotas = fleet_quotas(&account, true);
    let allow = |_e: &Entry| true;
    let route = |_id: &str| UsageAdmitsInputs {
        listed: true,
        ..Default::default()
    };
    let account_for = |_id: &str| Some(account.clone());
    let first = match choose_snapshot(
        &store,
        &read,
        &skips,
        None,
        &quotas,
        allow,
        route,
        |_| None,
        account_for,
    )
    .unwrap()
    {
        Choose::Chosen(c) => c,
        _ => panic!("expected first choice"),
    };
    let second_read = || {
        let mut entries = vec![a.clone()];
        let mut other = a.clone();
        other.name = "codex-b".into();
        other.profile = Some("alt".into());
        entries.insert(0, other);
        Ok(Some(entries))
    };
    let second = match choose_snapshot(
        &store,
        &second_read,
        &skips,
        None,
        &quotas,
        |_| true,
        route,
        |_| None,
        account_for,
    )
    .unwrap()
    {
        Choose::Chosen(c) => c,
        _ => panic!("expected second choice"),
    };
    restore_cursor(&store, &first).unwrap();
    let conn = rusqlite::Connection::open(store.join("worker-rotation.sqlite")).unwrap();
    let cursor: String = conn
        .query_row("SELECT agent FROM cursor WHERE id = 1", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(cursor, second.entry.name);
}
