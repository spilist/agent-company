use super::{Result, default_file, environment_value};
use std::fs;

pub(in crate::workspace) fn worker_setting(key: &str) -> Result<Option<String>> {
    if let Some(value) = std::env::var_os(key).filter(|value| !value.is_empty()) {
        return Ok(Some(
            value
                .into_string()
                .map_err(|_| format!("{key} must be UTF-8"))?,
        ));
    }
    if key != "AC_OVERLORD" && !key.starts_with("AC_WORKER_") {
        return Ok(None);
    }
    let path = default_file();
    let text = match fs::read(&path) {
        Ok(bytes) if bytes.len() <= 1024 * 1024 => String::from_utf8(bytes).ok(),
        _ => None,
    };
    Ok(text
        .and_then(|text| environment_value(&text, key))
        .filter(|value| !value.is_empty()))
}
