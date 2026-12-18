use super::{Result, generated, git};
use std::{fs, path::Path};

// Count visible bytes even on a damaged tree. Only a complete scan can justify
// stopping early once the slot is known to be over budget.
fn bytes(path: &Path, complete: &mut bool) -> u64 {
    let Ok(kind) = fs::symlink_metadata(path) else {
        *complete = false;
        return 0;
    };
    if !kind.is_dir() {
        return if kind.is_file() { kind.len() } else { 0 };
    }
    let Ok(entries) = fs::read_dir(path) else {
        *complete = false;
        return 0;
    };
    let mut total = 0;
    for entry in entries {
        match entry {
            Ok(entry) => total += bytes(&entry.path(), complete),
            Err(_) => *complete = false,
        }
    }
    total
}

pub(super) fn trim(directory: &Path, tree: &Path) -> Result<(u64, bool)> {
    let limit = match std::env::var("AC_SLOT_MEGABYTES") {
        Ok(text) => text
            .parse()
            .map_err(|_| "AC_SLOT_MEGABYTES must be a number")?,
        Err(_) => generated::default_megabytes(),
    };
    let mut complete = true;
    let megabytes = bytes(directory, &mut complete) / (1024 * 1024);
    if !complete {
        eprintln!("Slot size is a lower bound. Some paths could not be read.");
    }
    let trimmed = generated::overgrown(megabytes, limit);
    if trimmed {
        let remaining = if complete && git(tree, &["clean", "-ffdX", "--", "target"]).is_ok() {
            let size = bytes(directory, &mut complete) / (1024 * 1024);
            complete.then_some(size)
        } else {
            None
        };
        if generated::clear_remainder(remaining, limit)
            && let Err(error) = git(tree, &["clean", "-ffdX"])
        {
            eprintln!("Slot cleanup incomplete. {error}");
        }
    }
    Ok((megabytes, trimmed))
}
