use super::WORKERS;

pub const RESUME: &str = "state?workers=true&rows=resume";
pub const READINGS: &str = "state?workers=true&rows=readings";

pub fn worker_rows(name: &str, work: &str) -> String {
    let plain = |id: &str| crate::journal::store::validate_key(id).is_ok();
    if !plain(name) || !(work.is_empty() || plain(work)) {
        return WORKERS.to_owned();
    }
    format!("{WORKERS}&worker={name}&work={work}")
}
