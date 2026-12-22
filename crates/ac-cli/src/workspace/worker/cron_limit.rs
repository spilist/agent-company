use std::{
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
};

fn path(state: &Path, cli: &str) -> PathBuf {
    state.join(format!("cron-limit-{cli}"))
}

pub(super) fn limited(state: &Path, cli: &str, now: u64) -> bool {
    fs::read_to_string(path(state, cli))
        .ok()
        .and_then(|text| text.trim().parse::<u64>().ok())
        .is_some_and(|until| now < until)
}

pub(super) fn record(state: &Path, cli: &str, log: &Path) -> Option<u64> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    let until = BufReader::new(fs::File::open(log).ok()?)
        .split(b'\n')
        .map_while(Result::ok)
        .filter_map(|line| ac_agents::limit::refused_until(std::str::from_utf8(&line).ok()?, now))
        .max()?;
    fs::write(path(state, cli), until.to_string()).ok()?;
    Some(until)
}
