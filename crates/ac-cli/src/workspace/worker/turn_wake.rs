use super::{Result, credentials, turn};
use crate::journal::store::validate_key;
use std::{
    fs::{self, File},
    path::Path,
};

fn try_lock_worker(store: &Path, name: &str) -> Result<Option<File>> {
    let path = turn::record_path(store, name).with_extension("lock");
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let lock = File::create(path)?;
    match lock.try_lock() {
        Ok(()) => Ok(Some(lock)),
        Err(_) => Ok(None),
    }
}

fn names(store: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(store.join("worker-turns")) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let stem = name.strip_suffix(".json")?;
            validate_key(stem).ok()?;
            Some(stem.to_owned())
        })
        .collect()
}

pub(super) fn held_tasks(store: &Path) -> Vec<(String, Option<String>)> {
    names(store)
        .into_iter()
        .filter_map(|name| {
            let record = turn::load(store, &name).ok()?;
            if record["status"] == "failed" && record["interrupted"].as_bool() != Some(true) {
                return None;
            }
            let task = record["task"].as_str().map(str::to_owned);
            Some((name, task))
        })
        .collect()
}

fn wake_one(store: &Path, endpoint: &str, name: &str) -> Result<()> {
    let Some(lock) = try_lock_worker(store, name)? else {
        return Ok(());
    };
    let Ok(mut record) = turn::load(store, name) else {
        return Ok(());
    };
    let Some(starter) = record["starter"].as_str().map(str::to_owned) else {
        return Ok(());
    };
    let key = credentials::path(store, Some(&starter))?;
    if !key.exists() || !store.join("administration.key").exists() {
        return Ok(());
    }
    let admin = store.join("administration.key");
    let ctx = turn::Ctx {
        store,
        endpoint,
        key: &key,
        admin,
        acting: &starter,
        name,
    };
    super::turn_run::drive(&ctx, &mut record, false, lock)?;
    Ok(())
}

pub(crate) fn wake_all(store: &Path, endpoint: &str) {
    for name in names(store) {
        let store = store.to_path_buf();
        let endpoint = endpoint.to_owned();
        std::thread::spawn(move || {
            let _ = wake_one(&store, &endpoint, &name);
        });
    }
}
