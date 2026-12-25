use std::{
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
};

const RETRY: u64 = 3600;

fn path(state: &Path, cli: &str, model: Option<&str>) -> PathBuf {
    let name = match (cli, super::admission::is_gemini(model)) {
        ("agy", true) => "agy-gemini",
        ("agy", false) => "agy-other",
        _ => cli,
    };
    state.join(format!("cron-limit-{name}"))
}

pub(super) fn limited(state: &Path, cli: &str, model: Option<&str>, now: u64) -> bool {
    fs::read_to_string(path(state, cli, model))
        .ok()
        .and_then(|text| text.trim().parse::<u64>().ok())
        .is_some_and(|until| now < until)
}

pub(super) fn record(state: &Path, cli: &str, model: Option<&str>, log: &Path) -> Option<u64> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    BufReader::new(fs::File::open(log).ok()?)
        .split(b'\n')
        .map_while(Result::ok)
        .any(|line| std::str::from_utf8(&line).is_ok_and(ac_agents::limit::refused))
        .then_some(())?;
    let until = now + RETRY;
    fs::write(path(state, cli, model), until.to_string()).ok()?;
    Some(until)
}
