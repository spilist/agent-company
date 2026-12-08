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
mod tests;
