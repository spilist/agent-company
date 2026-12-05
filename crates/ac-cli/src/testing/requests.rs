use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub fn write(directory: &Path, key: &str, actor: &str, command: Value) -> PathBuf {
    let path = directory.join(format!("{key}.json"));
    fs::write(
        &path,
        json!({"key":key,"actor":actor,"command":command}).to_string(),
    )
    .unwrap();
    path
}
