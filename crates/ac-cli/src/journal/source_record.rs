use super::Result;
use crate::conversations::{self, Event};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{fs, io::Read, path::Path};

const RECORD_LIMIT: usize = 1024 * 1024;

#[cfg(target_os = "linux")]
fn open(path: &Path) -> Result<fs::File> {
    crate::storage::open_regular(path, false)
}

#[cfg(not(target_os = "linux"))]
fn open(_path: &Path) -> Result<fs::File> {
    Err("Bounded source verification is not supported on this platform".into())
}

fn hash_initial(
    reader: &mut impl Read,
    initial: u64,
    limit: Option<u64>,
    mut observe: impl FnMut(&[u8]) -> Result<()>,
) -> Result<(String, u64)> {
    let mut digest = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut size = 0u64;
    let mut bounded = reader.take(initial.saturating_add(1));
    loop {
        let n = match bounded.read(&mut buffer) {
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        if n == 0 {
            break;
        }
        size = size.checked_add(n as u64).ok_or("Source size overflow")?;
        if limit.is_some_and(|maximum| size > maximum) {
            return Err("Snapshot exceeds the 8 MiB attestation limit".into());
        }
        digest.update(&buffer[..n]);
        observe(&buffer[..n])?;
    }
    Ok((
        digest
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
        size,
    ))
}

pub fn verify(
    path: &Path,
    snapshot: &str,
    session: &str,
    target: i64,
    limit: Option<u64>,
) -> Result<Event> {
    if target <= 0 {
        return Err("Invalid source line".into());
    }
    let mut file = open(path)?;
    let before = file.metadata()?;
    if !before.is_file() {
        return Err("Preserved source must be a regular file".into());
    }
    if limit.is_some_and(|maximum| before.len() > maximum) {
        return Err(
            "Snapshot exceeds the 8 MiB attestation limit; use a qualified large-source path"
                .into(),
        );
    }
    let mut line = 1i64;
    let mut metadata = Vec::new();
    let mut metadata_verified = false;
    let mut event = Vec::new();
    let (computed, size) = hash_initial(&mut file, before.len(), limit, |chunk| {
        for part in chunk.split_inclusive(|byte| *byte == b'\n') {
            for (capture, output) in [
                (!metadata_verified && line <= 64, &mut metadata),
                (line == target, &mut event),
            ] {
                if capture {
                    if output.len().saturating_add(part.len()) > RECORD_LIMIT {
                        return Err("Source record exceeds the 1 MiB verification limit".into());
                    }
                    output.extend_from_slice(part);
                }
            }
            if part.last() == Some(&b'\n') {
                if !metadata_verified && line <= 64 {
                    let meta: Value = serde_json::from_slice(&metadata)?;
                    if meta["type"] == "session_meta" {
                        if meta["payload"]["id"] != session {
                            return Err("Source session identity does not match".into());
                        }
                        metadata_verified = true;
                    }
                    metadata.clear();
                }
                line = line.checked_add(1).ok_or("Source line overflow")?;
            }
        }
        Ok(())
    })?;
    let named = fs::symlink_metadata(path)?;
    if named.file_type().is_symlink()
        || !conversations::same_source(&before, &file.metadata()?)
        || !conversations::same_source(&before, &named)
        || size != before.len()
        || computed != snapshot
    {
        return Err("Preserved source snapshot is damaged or changed while reading".into());
    }
    if !event.ends_with(b"\n") {
        return Err("Source record is incomplete".into());
    }
    if !metadata_verified {
        return Err("Source session identity unavailable within the first 64 records".into());
    }
    let record: Value = serde_json::from_slice(&event)?;
    conversations::decode_record(&record)?
        .ok_or_else(|| "Source line is not a preserved event".into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn growing_source_read_stops_after_the_initial_extent() {
        let (_, size) =
            super::hash_initial(&mut std::io::repeat(42), 123_456, None, |_| Ok(())).unwrap();
        assert_eq!(size, 123_457);
        assert!(
            super::hash_initial(&mut std::io::repeat(42), 123_456, Some(123_456), |_| Ok(()))
                .is_err()
        );
    }

    #[test]
    fn interrupted_source_read_is_retried() {
        let (_, size) = super::hash_initial(
            &mut crate::test_io::InterruptedOnce::default(),
            0,
            None,
            |_| Ok(()),
        )
        .unwrap();
        assert_eq!(size, 1);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn metadata_beyond_the_bounded_prelude_is_unavailable() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("source");
        let data = format!(
            "{}{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"s\"}}}}\n{{\"type\":\"response_item\"}}\n",
            "{}\n".repeat(64)
        );
        std::fs::write(&path, data.as_bytes()).unwrap();
        let error = super::verify(
            &path,
            &crate::storage::digest(data.as_bytes()),
            "s",
            66,
            None,
        )
        .unwrap_err();
        assert!(error.to_string().contains("first 64 records"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn nonregular_source_is_rejected_without_waiting_for_a_writer() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("source");
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );
        let started = std::time::Instant::now();
        assert!(super::verify(&path, &"a".repeat(64), "session", 1, None).is_err());
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }
}
