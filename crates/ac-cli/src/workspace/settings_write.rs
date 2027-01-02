//! Line-preserving write for `ac workspace init`: known keys are updated in
//! place, lines init does not know keep their text and order, and the file
//! before the write is copied beside it as `FILE.bak` so it can be restored.

use super::Result;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

pub(super) fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// Full file name plus `.bak` (never extension replacement).
pub(super) fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".bak");
    PathBuf::from(name)
}

fn known_key(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    trimmed
        .split_once('=')
        .map(|(key, _)| key.trim().to_owned())
}

/// Merge `updates` into the existing text line by line. Known-key lines are
/// replaced as a whole (suffix comments go); every other line keeps its text
/// and order. Output uses LF. Known keys missing from the file are appended
/// in `order`. The new-or-empty case (canonical full render) is chosen by
/// the caller in `write_file`.
pub(super) fn merged_text(
    existing: &str,
    order: &[&str],
    updates: &BTreeMap<String, String>,
) -> String {
    let known: BTreeSet<&str> = updates.keys().map(String::as_str).collect();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut out = String::new();
    for line in existing.lines() {
        match known_key(line) {
            Some(key) if known.contains(key.as_str()) => {
                let value = updates.get(&key).cloned().unwrap_or_default();
                out.push_str(&format!("{key}={value}\n"));
                seen.insert(key);
            }
            _ => out.push_str(&format!("{line}\n")),
        }
    }
    for key in order {
        if known.contains(key) && !seen.contains(key.to_string().as_str()) {
            let value = updates.get(*key).cloned().unwrap_or_default();
            out.push_str(&format!("{key}={value}\n"));
        }
    }
    out
}

/// Bare inputs seed from their `AC_*` counterpart so a derived-only file
/// keeps its custom values instead of taking the defaults.
pub(super) fn seed_inputs(all: &mut BTreeMap<String, String>) {
    let pairs = [
        ("STORE", "AC_STORE"),
        ("ASSETS", "AC_ASSETS"),
        ("BIND", "AC_BIND"),
        ("OVERLORD", "AC_OVERLORD"),
        ("COMMANDER_LOGIN", "AC_COMMANDER_LOGIN"),
    ];
    for (bare, derived) in pairs {
        if all.get(bare).is_none_or(String::is_empty)
            && let Some(value) = all.get(derived).cloned()
            && !value.is_empty()
        {
            all.insert(bare.to_owned(), value);
        }
    }
}

/// Build the new text (canonical full render for a new or empty file,
/// line-merged otherwise) and write it.
pub(super) fn write_file(
    path: &Path,
    existing: &str,
    order: &[&str],
    all: &BTreeMap<String, String>,
    full: &str,
) -> Result<Option<PathBuf>> {
    let text = if existing.trim().is_empty() {
        full.to_owned()
    } else {
        let updates: BTreeMap<String, String> = order
            .iter()
            .filter_map(|key| all.get(*key).map(|value| (key.to_string(), value.clone())))
            .collect();
        merged_text(existing, order, &updates)
    };
    write(path, &text)
}

/// Copy the current file to `FILE.bak` (single generation), write the new
/// text via tmp+rename, and keep the original file mode. A failed backup
/// aborts before anything is written. Returns the backup path when one was
/// made.
pub(super) fn write(path: &Path, text: &str) -> Result<Option<PathBuf>> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let meta = fs::metadata(path).ok();
    let mode = meta.as_ref().map(|meta| meta.permissions());
    let mut backup = None;
    if meta.as_ref().is_some_and(|meta| meta.len() > 0) {
        let target = backup_path(path);
        fs::copy(path, &target)?;
        if let Some(mode) = &mode {
            fs::set_permissions(&target, mode.clone())?;
        }
        backup = Some(target);
    }
    let mut temporary = path.to_path_buf();
    temporary.set_extension("env.tmp");
    fs::write(&temporary, text)?;
    if let Some(mode) = mode {
        fs::set_permissions(&temporary, mode)?;
    }
    fs::rename(&temporary, path)?;
    Ok(backup)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn updates(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    }

    #[test]
    fn known_lines_update_in_place_and_unknown_lines_stay_verbatim() {
        let existing =
            "# keep me\nAC_REPOSITORY=/old\nTAILNET=old.ts.net\nstray line\nAC_SEAT_KEY=seat1\n";
        let merged = merged_text(
            existing,
            &["TAILNET"],
            &updates(&[("TAILNET", "new.ts.net")]),
        );
        assert!(merged.contains("# keep me\n"));
        assert!(merged.contains("AC_REPOSITORY=/old\n"));
        assert!(merged.contains("stray line\n"));
        assert!(merged.contains("AC_SEAT_KEY=seat1\n"));
        assert!(merged.contains("TAILNET=new.ts.net\n"));
        assert!(!merged.contains("TAILNET=old"));
    }

    #[test]
    fn duplicate_and_missing_known_keys_are_all_updated_or_appended() {
        let existing = "TAILNET=a.ts.net\nTAILNET=b.ts.net\n";
        let merged = merged_text(
            existing,
            &["TAILNET", "MACHINE"],
            &updates(&[("TAILNET", "c.ts.net"), ("MACHINE", "vinc")]),
        );
        assert_eq!(merged.matches("TAILNET=c.ts.net").count(), 2);
        assert!(merged.contains("MACHINE=vinc\n"));
    }

    #[test]
    fn seed_inputs_seed_every_bare_key_from_its_derived_counterpart() {
        let mut all = updates(&[
            ("AC_STORE", "/store"),
            ("AC_ASSETS", "/assets"),
            ("AC_BIND", "127.0.0.1:4817"),
            ("AC_OVERLORD", "http://127.0.0.1:7378"),
            ("AC_COMMANDER_LOGIN", "a@x"),
        ]);
        seed_inputs(&mut all);
        assert_eq!(all.get("STORE").unwrap(), "/store");
        assert_eq!(all.get("ASSETS").unwrap(), "/assets");
        assert_eq!(all.get("BIND").unwrap(), "127.0.0.1:4817");
        assert_eq!(all.get("OVERLORD").unwrap(), "http://127.0.0.1:7378");
        assert_eq!(all.get("COMMANDER_LOGIN").unwrap(), "a@x");
    }

    #[test]
    fn dual_assets_lines_sync_to_one_release_path_in_place_or_appended() {
        let updates = updates(&[
            ("ASSETS", "/new/workspace"),
            ("AC_ASSETS", "/new/workspace"),
        ]);
        let existing = "ASSETS=/old/workspace\nAC_REPOSITORY=keep\nAC_ASSETS=/old/workspace\n";
        let merged = merged_text(existing, &["ASSETS", "AC_ASSETS"], &updates);
        assert_eq!(
            merged,
            "ASSETS=/new/workspace\nAC_REPOSITORY=keep\nAC_ASSETS=/new/workspace\n"
        );
        let existing = "AC_ASSETS=/old/workspace\nAC_REPOSITORY=keep\n";
        let merged = merged_text(existing, &["ASSETS", "AC_ASSETS"], &updates);
        assert_eq!(
            merged,
            "AC_ASSETS=/new/workspace\nAC_REPOSITORY=keep\nASSETS=/new/workspace\n"
        );
    }

    #[test]
    fn backup_path_appends_after_the_full_name() {
        assert_eq!(
            backup_path(Path::new("workspace.env")).to_str().unwrap(),
            "workspace.env.bak"
        );
    }
}
