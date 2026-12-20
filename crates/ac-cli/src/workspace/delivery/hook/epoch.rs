use crate::{
    storage,
    workspace::reply_config::{self, folder},
};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn named(endpoint: &str, suffix: &str) -> Option<PathBuf> {
    folder("input-published")
        .map(|dir| dir.join(format!("{}{suffix}", storage::digest(endpoint.as_bytes()))))
}

pub(super) fn publication(endpoint: &str) -> Option<PathBuf> {
    named(endpoint, "")
}

pub(super) fn current(endpoint: &str) -> Option<String> {
    let text = reply_config::read_regular(&named(endpoint, ".epoch")?).ok()?;
    Some(text.trim().to_string()).filter(|token| !token.is_empty())
}

pub(in crate::workspace) fn advance(endpoint: &str) -> std::io::Result<()> {
    let Some(file) = named(endpoint, ".epoch") else {
        return Ok(());
    };
    let Some(dir) = file.parent() else {
        return Ok(());
    };
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let token = format!(
        "{nanos}-{}-{}\n",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    let written =
        storage::create_directory(dir).and_then(|()| reply_config::write(dir, &file, &token));
    if written.is_err() {
        let _ = std::fs::remove_file(&file);
    }
    written
}

pub(super) fn read_or_start(endpoint: &str) -> Option<String> {
    current(endpoint).or_else(|| {
        advance(endpoint).ok()?;
        current(endpoint)
    })
}
