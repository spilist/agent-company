use super::{Result, generated};
use sha2::{Digest, Sha256};
use std::{io::Read, path::Path};

/// Verify the archived digest while comparing its committed prefix.
pub fn verify_prefix(path: &Path, digest: &str, incoming: &[u8], consumed: usize) -> Result<bool> {
    verify(path, Some(digest), incoming, consumed, false)
}

/// Compare the complete archived file to input whose digest is already known.
pub fn equal_file(path: &Path, incoming: &[u8]) -> Result<bool> {
    verify(path, None, incoming, incoming.len(), true)
}

fn verify(
    path: &Path,
    digest: Option<&str>,
    incoming: &[u8],
    consumed: usize,
    exact: bool,
) -> Result<bool> {
    let mut source = crate::storage::open_regular(path, true)?;
    let before = source.metadata()?;
    let (actual, position, matches) = scan(
        &mut source,
        before.len(),
        incoming,
        consumed,
        digest.is_some(),
    )?;
    let named = std::fs::metadata(path)?;
    if !super::same_source(&before, &source.metadata()?)
        || !super::same_source(&before, &named)
        || u64::try_from(position)? != before.len()
    {
        return Err("Archived source changed while reading".into());
    }
    if digest.is_some_and(|expected| actual.as_deref() != Some(expected)) {
        return Err("Archived source digest is damaged".into());
    }
    if consumed > position {
        if exact {
            return Ok(false);
        }
        return Err("Preserved source coverage exceeds its snapshot".into());
    }
    Ok(matches && (!exact || position == incoming.len()))
}

fn scan(
    source: &mut impl Read,
    initial: u64,
    incoming: &[u8],
    consumed: usize,
    hash_required: bool,
) -> Result<(Option<String>, usize, bool)> {
    let mut hash = hash_required.then(Sha256::new);
    let mut buffer = [0u8; 64 * 1024];
    let mut position = 0usize;
    let mut matches = consumed <= incoming.len();
    let mut bounded = source.take(initial.saturating_add(1));
    loop {
        let read = match bounded.read(&mut buffer) {
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        if read == 0 {
            break;
        }
        if let Some(hash) = &mut hash {
            hash.update(&buffer[..read]);
        }
        let prefix_bytes = consumed.saturating_sub(position).min(read);
        if prefix_bytes > 0 {
            let tail = incoming.get(position..).unwrap_or(&[]);
            matches &= generated::source_continues(&buffer[..prefix_bytes], tail);
        }
        position = position
            .checked_add(read)
            .ok_or("Archived source size overflow")?;
    }
    let actual = hash.map(|hash| {
        hash.finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    });
    Ok((actual, position, matches))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn growing_archive_stops_at_initial_length_plus_one() {
        let (_, read, _) = scan(&mut std::io::repeat(1), 123_456, &[], 0, true).unwrap();
        assert_eq!(read, 123_457);
    }

    #[test]
    fn interrupted_archive_read_is_retried() {
        let (_, size, _) = scan(
            &mut crate::test_io::InterruptedOnce::default(),
            0,
            &[],
            0,
            false,
        )
        .unwrap();
        assert_eq!(size, 1);
    }

    #[cfg(unix)]
    #[test]
    fn regular_symlink_target_preserves_replay_compatibility() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        let link = dir.path().join("link");
        std::fs::write(&target, b"original").unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(equal_file(&link, b"original").unwrap());
        assert!(
            verify_prefix(
                &link,
                &crate::storage::digest(b"original"),
                b"original plus",
                8
            )
            .unwrap()
        );
    }

    #[test]
    fn streaming_verification_preserves_prefix_and_damage_rules_across_chunks() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("snapshot");
        let original: Vec<u8> = (0..150_000).map(|n| (n % 251) as u8).collect();
        std::fs::write(&path, &original).unwrap();
        let digest = crate::storage::digest(&original);
        let mut extended = original.clone();
        extended.extend_from_slice(b"new tail");
        assert!(verify_prefix(&path, &digest, &extended, original.len()).unwrap());
        assert!(!equal_file(&path, &extended).unwrap());
        assert!(!verify_prefix(&path, &digest, &extended[..100], original.len()).unwrap());
        let mut changed = extended.clone();
        changed[65_535] ^= 1;
        assert!(!verify_prefix(&path, &digest, &changed, original.len()).unwrap());
        assert!(equal_file(&path, &original).unwrap());
        assert!(verify_prefix(&path, &"0".repeat(64), &original, original.len()).is_err());
        assert!(verify_prefix(&path, &digest, &extended, original.len() + 1).is_err());
        for consumed in [0, 1, 65_535, 65_536, 65_537, original.len()] {
            for input in [&original[..], &extended[..], &extended[..100], &changed[..]] {
                assert_eq!(
                    verify_prefix(&path, &digest, input, consumed).unwrap(),
                    generated::source_continues(&original[..consumed], input),
                );
            }
        }
    }
}
