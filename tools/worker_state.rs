use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub type Result<T> = std::result::Result<T, String>;
pub const DEFAULT_INTERVAL_SECS: u64 = 20 * 60 * 60;

#[derive(Default)]
pub struct State {
    pub last_success_at: BTreeMap<String, u64>,
    pub retry_pending: BTreeSet<String>,
    pub deferrals: BTreeMap<String, u64>,
    pub last_status: BTreeMap<String, String>,
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn path() -> Result<PathBuf> {
    if let Some(value) = env::var_os("AC_WORKER_UPDATE_STATE") {
        let path = PathBuf::from(value);
        return path
            .is_absolute()
            .then_some(path)
            .ok_or_else(|| "AC_WORKER_UPDATE_STATE must be absolute".to_string());
    }
    let home = env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| "HOME must be absolute".to_string())?;
    Ok(home.join(".local/state/agent-company/worker-update-state.json"))
}

pub fn interval_secs() -> Result<u64> {
    let Some(value) = env::var_os("AC_WORKER_UPDATE_INTERVAL_SECS") else {
        return Ok(DEFAULT_INTERVAL_SECS);
    };
    value
        .to_str()
        .and_then(|text| text.parse::<u64>().ok())
        .ok_or_else(|| "AC_WORKER_UPDATE_INTERVAL_SECS must be a whole number".to_string())
}

pub fn load(file: &Path) -> Result<State> {
    let bytes = match fs::read(file) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(State::default()),
        Err(error) => return Err(format!("cannot read update state: {error}")),
    };
    let value: Value =
        serde_json::from_slice(&bytes).map_err(|_| "update state is not valid JSON".to_string())?;
    let last_success_at = map(&value, "last_success_at")
        .into_iter()
        .filter_map(|(k, v)| v.as_u64().map(|n| (k, n)))
        .collect();
    let retry_pending = map(&value, "retry_pending")
        .into_iter()
        .filter_map(|(k, v)| v.as_bool().filter(|b| *b).map(|_| k))
        .collect();
    let deferrals = map(&value, "deferrals")
        .into_iter()
        .filter_map(|(k, v)| v.as_u64().map(|n| (k, n)))
        .collect();
    let last_status = map(&value, "last_status")
        .into_iter()
        .filter_map(|(k, v)| v.as_str().map(|s| (k, s.to_owned())))
        .collect();
    Ok(State {
        last_success_at,
        retry_pending,
        deferrals,
        last_status,
    })
}

fn map(value: &Value, key: &str) -> BTreeMap<String, Value> {
    value[key]
        .as_object()
        .map(|object| object.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default()
}

pub fn save(file: &Path, state: &State) -> Result<()> {
    let parent = file
        .parent()
        .ok_or_else(|| "update state path has no parent".to_string())?;
    fs::create_dir_all(parent).map_err(|e| format!("cannot create state directory: {e}"))?;
    let retry_pending: BTreeMap<_, _> = state
        .retry_pending
        .iter()
        .map(|name| (name.clone(), true))
        .collect();
    let value = json!({
        "last_success_at": state.last_success_at,
        "retry_pending": retry_pending,
        "deferrals": state.deferrals,
        "last_status": state.last_status,
    });
    let bytes = (serde_json::to_string_pretty(&value)
        .map_err(|e| format!("cannot encode update state: {e}"))?
        + "\n")
        .into_bytes();
    let temp = tempfile::Builder::new()
        .prefix(".worker-update-state-")
        .tempfile_in(parent)
        .map_err(|e| format!("cannot create update state temporary file: {e}"))?;
    fs::write(temp.path(), bytes).map_err(|e| format!("cannot write update state: {e}"))?;
    fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o600))
        .map_err(|e| format!("cannot protect update state: {e}"))?;
    temp.persist(file)
        .map_err(|e| format!("cannot publish update state: {}", e.error))?;
    Ok(())
}
