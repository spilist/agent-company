use super::Result;
use crate::conversations::{self, Event};
use serde_json::Value;
use std::path::Path;

const RECORD_LIMIT: usize = 1024 * 1024;

/// Reads one record of a preserved snapshot through the archive's reader, which checks the digest.
pub fn verify(
    root: &Path,
    snapshot: &str,
    session: &str,
    target: i64,
    limit: Option<u64>,
    agent: Option<&str>,
) -> Result<Event> {
    if target <= 0 {
        return Err("Invalid source line".into());
    }
    let stored = conversations::open_snapshot(root, snapshot)?;
    if limit.is_some_and(|maximum| stored.length > maximum) {
        return Err(
            "Snapshot exceeds the 8 MiB attestation limit; use a qualified large-source path"
                .into(),
        );
    }
    let mut line = 1i64;
    let mut metadata = Vec::new();
    let mut metadata_verified = false;
    let mut event = Vec::new();
    stored.verify(|chunk| {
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
                    if let Ok(Some(found)) =
                        conversations::decode_record(agent, &meta).map(|decoded| decoded.session)
                    {
                        if found != session {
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
    if !event.ends_with(b"\n") {
        return Err("Source record is incomplete".into());
    }
    if !metadata_verified {
        return Err("Source session identity unavailable within the first 64 records".into());
    }
    let record: Value = serde_json::from_slice(&event)?;
    conversations::decode_record(agent, &record)?
        .event
        .ok_or_else(|| "Source line is not a preserved event".into())
}

#[cfg(test)]
mod tests;
