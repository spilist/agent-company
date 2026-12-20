use super::{Result, Setting};

pub fn environment_setting(key: &str) -> Result<Option<String>> {
    match std::env::var_os(key).filter(|v| !v.is_empty()) {
        None => Ok(None),
        Some(value) => Ok(Some(
            value
                .into_string()
                .map_err(|_| format!("{key} must be UTF-8"))?,
        )),
    }
}

pub fn profile_setting(agent: &str, setting: Setting) -> Result<Option<String>> {
    setting(&format!("AC_WORKER_PROFILE_{}", agent.to_ascii_uppercase()))
}
