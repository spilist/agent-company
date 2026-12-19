use sha2::{Digest, Sha256};
use std::{
    fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

type Result<T> = super::super::Result<T>;

pub(super) fn key(
    thread: &str,
    options: &[String],
    checkout: &Path,
    implementation: &str,
) -> String {
    let mut digest = Sha256::new();
    digest.update(b"ac-rule-preparation-v1\0");
    digest.update(thread.as_bytes());
    digest.update(b"\0");
    digest.update(checkout.to_string_lossy().as_bytes());
    digest.update(b"\0");
    digest.update(implementation.as_bytes());
    for option in options {
        digest.update(b"\0");
        digest.update(option.as_bytes());
    }
    hex(digest.finalize())
}

pub(super) fn store(
    root: &Path,
    key: &str,
    implementation: &str,
    cache: Option<&str>,
) -> Result<()> {
    let directory = root.join("rule-preparations");
    fs::create_dir_all(&directory)?;
    let body = format!("{implementation}\n{}", cache.unwrap_or_default());
    let encoded = format!("{}\n{body}", digest(format!("{key}\0{body}").as_bytes()));
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temporary = directory.join(format!(".{key}-{}-{stamp}.tmp", std::process::id()));
    fs::write(&temporary, encoded)?;
    fs::rename(temporary, directory.join(format!("{key}.txt")))?;
    Ok(())
}

pub(super) fn read(root: &Path, key: &str, implementation: &str) -> Result<Option<Option<String>>> {
    let path = root.join("rule-preparations").join(format!("{key}.txt"));
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let (expected, body) = text
        .split_once('\n')
        .ok_or("The prepared rule changes are damaged; use workspace ask")?;
    if expected != digest(format!("{key}\0{body}").as_bytes()) {
        return Err("The prepared rule changes are damaged; use workspace ask".into());
    }
    let (stored, cache) = body
        .split_once('\n')
        .ok_or("The prepared rule changes are damaged; use workspace ask")?;
    if stored != implementation {
        return Ok(None);
    }
    Ok(Some((!cache.is_empty()).then(|| cache.to_owned())))
}

fn digest(bytes: &[u8]) -> String {
    hex(Sha256::digest(bytes))
}

fn hex(bytes: impl AsRef<[u8]>) -> String {
    bytes
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preparation_binds_the_checkout_options_and_implementation() {
        let root = tempfile::tempdir().unwrap();
        let checkout = root.path().join("checkout");
        let options = vec!["Install abc".to_owned(), "Hold".to_owned()];
        let prepared_key = key("thread", &options, &checkout, "implementation");
        store(root.path(), &prepared_key, "implementation", Some("cache")).unwrap();
        assert_eq!(
            read(root.path(), &prepared_key, "implementation").unwrap(),
            Some(Some("cache".to_owned()))
        );
        assert_eq!(read(root.path(), &prepared_key, "upgraded").unwrap(), None);
        assert_ne!(
            prepared_key,
            key(
                "thread",
                &["Install abc".to_owned()],
                &checkout,
                "implementation"
            )
        );
    }

    #[test]
    fn every_comparison_module_is_in_the_implementation_digest() {
        let source = include_str!("../rule_changes.rs");
        let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/workspace/rule_changes");
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if name.ends_with(".rs") && name != "tests.rs" {
                let included = format!("include_bytes!(\"rule_changes/{name}\")");
                assert!(source.contains(&included), "{name} is not fingerprinted");
            }
        }
    }

    #[test]
    fn a_damaged_preparation_is_refused() {
        let root = tempfile::tempdir().unwrap();
        let prepared_key = key("thread", &[], Path::new("checkout"), "implementation");
        store(root.path(), &prepared_key, "implementation", None).unwrap();
        fs::write(
            root.path()
                .join("rule-preparations")
                .join(format!("{prepared_key}.txt")),
            "damaged",
        )
        .unwrap();
        assert!(
            read(root.path(), &prepared_key, "implementation")
                .unwrap_err()
                .to_string()
                .contains("damaged")
        );
    }
}
