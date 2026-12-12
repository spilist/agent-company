//! The enabled seat timer keeps Overlord's demand-gated collector awake even without work.
use super::{overlord, rotation, rotation_generated::refresh_due};
use ac_agents::account::Binding;
use serde_json::{Value, json};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

pub(super) fn periodic(skip: &[String]) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let Ok(mut last) = LAST.try_lock() else {
        return;
    };
    if last.is_some_and(|at| !refresh_due(at.elapsed().as_secs())) {
        return;
    }
    *last = Some(Instant::now());
    let Ok(base) = super::reclaim::base() else {
        return;
    };
    let _ = overlord::quotas(&base);
    if !skip.iter().any(|name| name == "muse")
        && let Ok(path) = super::seat::agents_path()
        && let Ok(entries) = rotation::configured(&path)
        && let Ok(binding) = Binding::discover("muse")
        && entries.is_none_or(|entries| {
            entries
                .iter()
                .any(|e| e.agent == "muse" && e.enabled && e.account == binding.account())
        })
        && let Some(spec) = ac_agents::worker::worker("muse")
        && overlord::capabilities(&base).is_ok_and(|caps| overlord::observes(&caps, spec))
    {
        let _ = muse(&binding);
    }
}

struct Sample {
    profile: String,
    at: Instant,
    account: Option<Value>,
}

static CACHE: Mutex<Option<Sample>> = Mutex::new(None);

pub(super) fn cached(profile: &str) -> Option<Value> {
    CACHE
        .try_lock()
        .ok()?
        .as_ref()
        .filter(|s| s.profile == profile)?
        .account
        .clone()
}

pub(super) fn muse(binding: &Binding) -> Option<Value> {
    let mut slot = CACHE.lock().ok()?;
    if let Some(sample) = slot.as_ref()
        && sample.profile == binding.account()
        && !refresh_due(sample.at.elapsed().as_secs())
    {
        return sample.account.clone();
    }
    let mut command = binding.command("muse").ok()?;
    command.args(["usage", "--json"]);
    let at = Instant::now();
    let account = crate::workspace::landing::bounded_for(command, &[], Duration::from_secs(5))
        .ok()
        .and_then(|output| {
            binding.verify().ok()?;
            convert(binding.account(), &serde_json::from_slice(&output).ok()?)
        });
    *slot = Some(Sample {
        profile: binding.account().to_string(),
        at,
        account: account.clone(),
    });
    account
}

fn convert(id: &str, usage: &Value) -> Option<Value> {
    let allowance = &usage["allowance"];
    let updated = allowance["asOfMs"].as_u64().filter(|n| *n > 0)?;
    let mut windows = Vec::new();
    for key in ["window", "weekly"] {
        let used = allowance[key]["usedPercent"]
            .as_f64()
            .filter(|n| (0.0..=100.0).contains(n))?;
        let reset = allowance[key]["resetsAtMs"]
            .as_u64()
            .filter(|n| *n > updated)?;
        windows.push(json!({"remaining":100.0-used, "resets_at":reset / 1000}));
    }
    Some(json!({"provider":"muse", "id":id, "updated_at":updated, "windows":windows}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn muse_requires_both_windows_and_preserves_exhaustion() {
        let mut usage =
            json!({"allowance":{"asOfMs":5000,"window":{"usedPercent":10,"resetsAtMs":8000}}});
        assert!(convert("profile", &usage).is_none());
        usage["allowance"]["weekly"] = json!({"usedPercent":100,"resetsAtMs":14000});
        let q = convert("profile", &usage).unwrap();
        assert_eq!(q["windows"][1]["remaining"].as_f64(), Some(0.0));
        assert_eq!(q["windows"][1]["resets_at"], 14);
        usage["allowance"]["weekly"]["usedPercent"] = json!(-1);
        assert!(convert("profile", &usage).is_none());
    }
}

#[test]
#[ignore = "requires local Overlord, Muse login and AC_OVERLORD"]
fn measure_worker_discovery() {
    let base = super::reclaim::base().unwrap();
    let start = Instant::now();
    periodic(&[]);
    let first = start.elapsed();
    let repeated = Instant::now();
    for _ in 0..100_000 {
        periodic(&[]);
    }
    let timer = repeated.elapsed() / 100_000;
    let feed = Instant::now();
    for _ in 0..20 {
        overlord::quotas(&base).unwrap();
        overlord::capabilities(&base).unwrap();
    }
    let feed = feed.elapsed() / 20;
    let login = Instant::now();
    for _ in 0..100 {
        for spec in ac_agents::worker::WORKERS {
            let _ = Binding::discover(spec.name);
        }
    }
    let login = login.elapsed() / 100;
    let binding = Binding::discover("muse").unwrap();
    assert!(muse(&binding).is_some());
    println!("due={first:?} timer={timer:?} local_quota_and_caps={feed:?} all_profiles={login:?}");
}
