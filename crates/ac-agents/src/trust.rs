//! Provider-specific folder trust file formats. Policy and ownership belong to the caller.
use crate::Result;
use serde_json::{Map, Value};
use std::{
    fs,
    io::{ErrorKind, Write},
    path::Path,
};
use toml_edit::{DocumentMut, Item, Table, value};

fn path_key(path: &Path) -> Result<&str> {
    if !path.is_absolute() {
        return Err("trust path must be absolute".into());
    }
    path.to_str()
        .ok_or_else(|| "trust path is not UTF-8".into())
}

fn read(path: &Path) -> Result<Option<String>> {
    match fs::symlink_metadata(path) {
        Ok(meta) if !meta.file_type().is_file() => {
            return Err("trust configuration is not a regular file".into());
        }
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
        _ => {}
    }
    Ok(Some(fs::read_to_string(path)?))
}

fn save(path: &Path, before: Option<&str>, content: &str) -> Result<()> {
    let parent = path.parent().ok_or("missing configuration directory")?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    if let Ok(meta) = fs::metadata(path) {
        temp.as_file().set_permissions(meta.permissions())?;
    }
    temp.write_all(content.as_bytes())?;
    temp.as_file().sync_all()?;
    if read(path)?.as_deref() != before {
        return Err("trust configuration changed while editing; retry".into());
    }
    temp.persist(path)?;
    Ok(())
}

fn config(
    home: &Path,
    variable: &str,
    default: &str,
    filename: &str,
) -> Result<std::path::PathBuf> {
    let dir = std::env::var_os(variable)
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from);
    if dir.as_ref().is_some_and(|p| !p.is_absolute()) || !home.is_absolute() {
        return Err(format!("{variable} and HOME must be absolute").into());
    }
    Ok(dir.unwrap_or_else(|| home.join(default)).join(filename))
}
pub fn codex_config(home: &Path) -> Result<std::path::PathBuf> {
    config(home, "CODEX_HOME", ".codex", "config.toml")
}
pub fn claude_config(home: &Path) -> Result<std::path::PathBuf> {
    config(home, "CLAUDE_CONFIG_DIR", "", ".claude.json")
}
fn codex_doc(home: &Path) -> Result<(std::path::PathBuf, Option<String>, DocumentMut)> {
    let path = codex_config(home)?;
    let original = read(&path)?;
    let doc = original.as_deref().unwrap_or("").parse::<DocumentMut>()?;
    Ok((path, original, doc))
}
fn codex_entry<'a>(doc: &'a DocumentMut, key: &str) -> Option<&'a Item> {
    doc.get("projects")?
        .as_table_like()?
        .get(key)?
        .as_table_like()?
        .get("trust_level")
}
pub fn codex_present(home: &Path, slot: &Path) -> Result<bool> {
    let (_, _, doc) = codex_doc(home)?;
    Ok(codex_entry(&doc, path_key(slot)?).is_some())
}
pub fn codex_add(home: &Path, slot: &Path) -> Result<()> {
    let (path, original, mut doc) = codex_doc(home)?;
    let key = path_key(slot)?;
    if codex_entry(&doc, key).is_some() {
        return Err("trust entry already exists".into());
    }
    if !doc.contains_key("projects") {
        doc["projects"] = Item::Table(Table::new());
    }
    let projects = doc["projects"]
        .as_table_like_mut()
        .ok_or("projects is not a table")?;
    if !projects.contains_key(key) {
        projects.insert(key, Item::Table(Table::new()));
    }
    let project = projects
        .get_mut(key)
        .and_then(Item::as_table_like_mut)
        .ok_or("project is not a table")?;
    project.insert("trust_level", value("trusted"));
    save(&path, original.as_deref(), &doc.to_string())
}
pub fn codex_remove(home: &Path, slot: &Path) -> Result<bool> {
    let (path, original, mut doc) = codex_doc(home)?;
    let key = path_key(slot)?;
    if codex_entry(&doc, key).and_then(Item::as_str) != Some("trusted") {
        return Ok(false);
    }
    let projects = doc["projects"]
        .as_table_like_mut()
        .ok_or("projects is not a table")?;
    let project = projects
        .get_mut(key)
        .and_then(Item::as_table_like_mut)
        .ok_or("project is not a table")?;
    project.remove("trust_level");
    save(&path, original.as_deref(), &doc.to_string())?;
    Ok(true)
}

fn claude_doc(home: &Path) -> Result<(std::path::PathBuf, Option<String>, Value)> {
    let path = claude_config(home)?;
    let original = read(&path)?;
    let doc = serde_json::from_str(original.as_deref().unwrap_or("{}"))?;
    Ok((path, original, doc))
}
fn claude_entry<'a>(doc: &'a Value, key: &str) -> Option<&'a Value> {
    doc.get("projects")?.get(key)?.get("hasTrustDialogAccepted")
}
pub fn claude_present(home: &Path, slot: &Path) -> Result<bool> {
    let (_, _, doc) = claude_doc(home)?;
    Ok(claude_entry(&doc, path_key(slot)?).is_some())
}
pub fn claude_add(home: &Path, slot: &Path) -> Result<()> {
    let (path, original, mut doc) = claude_doc(home)?;
    let key = path_key(slot)?;
    if claude_entry(&doc, key).is_some() {
        return Err("trust entry already exists".into());
    }
    let root = doc
        .as_object_mut()
        .ok_or("configuration is not an object")?;
    let projects = root
        .entry("projects")
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or("projects is not an object")?;
    let project = projects
        .entry(key)
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or("project is not an object")?;
    project.insert("hasTrustDialogAccepted".into(), Value::Bool(true));
    save(
        &path,
        original.as_deref(),
        &format!("{}\n", serde_json::to_string_pretty(&doc)?),
    )
}
pub fn claude_remove(home: &Path, slot: &Path) -> Result<bool> {
    let (path, original, mut doc) = claude_doc(home)?;
    let key = path_key(slot)?;
    if claude_entry(&doc, key) != Some(&Value::Bool(true)) {
        return Ok(false);
    }
    doc["projects"][key]
        .as_object_mut()
        .ok_or("project is not an object")?
        .remove("hasTrustDialogAccepted");
    save(
        &path,
        original.as_deref(),
        &format!("{}\n", serde_json::to_string_pretty(&doc)?),
    )?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn provider_entries_round_trip_without_clobbering_other_settings() {
        // The test process must not inherit provider overrides that point to a real account.
        if std::env::var_os("CODEX_HOME").is_some()
            || std::env::var_os("CLAUDE_CONFIG_DIR").is_some()
        {
            return;
        }
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let slot = home.join("slots/1/tree");
        fs::create_dir(home.join(".codex")).unwrap();
        fs::write(
            home.join(".codex/config.toml"),
            "# keep\nmodel = 'example'\n[projects.\"/existing\"]\ntrust_level = 'untrusted'\n",
        )
        .unwrap();
        fs::write(
            home.join(".claude.json"),
            r#"{"other":42,"projects":{"/existing":{"hasTrustDialogAccepted":false,"extra":1}}}"#,
        )
        .unwrap();
        assert!(!codex_present(home, &slot).unwrap());
        assert!(!claude_present(home, &slot).unwrap());
        codex_add(home, &slot).unwrap();
        claude_add(home, &slot).unwrap();
        assert!(codex_present(home, &slot).unwrap());
        assert!(claude_present(home, &slot).unwrap());
        assert!(codex_add(home, &slot).is_err());
        assert!(claude_add(home, &slot).is_err());
        assert!(codex_remove(home, &slot).unwrap());
        assert!(claude_remove(home, &slot).unwrap());
        assert!(!codex_remove(home, &slot).unwrap());
        assert!(!claude_remove(home, &slot).unwrap());
        let code = fs::read_to_string(home.join(".codex/config.toml")).unwrap();
        assert!(code.contains("# keep") && code.contains("untrusted"));
        let claude: Value =
            serde_json::from_str(&fs::read_to_string(home.join(".claude.json")).unwrap()).unwrap();
        assert_eq!(claude["other"], 42);
        assert_eq!(
            claude["projects"]["/existing"]["hasTrustDialogAccepted"],
            false
        );
    }
    #[test]
    fn changed_or_existing_trust_is_never_overwritten_or_removed() {
        if std::env::var_os("CODEX_HOME").is_some()
            || std::env::var_os("CLAUDE_CONFIG_DIR").is_some()
        {
            return;
        }
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let slot = Path::new("/existing");
        fs::create_dir(home.join(".codex")).unwrap();
        fs::write(
            home.join(".codex/config.toml"),
            "[projects.\"/existing\"]\ntrust_level = 'untrusted'\n",
        )
        .unwrap();
        fs::write(
            home.join(".claude.json"),
            r#"{"projects":{"/existing":{"hasTrustDialogAccepted":false}}}"#,
        )
        .unwrap();
        assert!(codex_present(home, slot).unwrap() && claude_present(home, slot).unwrap());
        assert!(codex_add(home, slot).is_err() && claude_add(home, slot).is_err());
        assert!(!codex_remove(home, slot).unwrap() && !claude_remove(home, slot).unwrap());
    }
}
