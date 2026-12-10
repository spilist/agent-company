use crate::{storage, workspace::Result};
use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

pub(super) fn every(
    seconds: u64,
    store: PathBuf,
    work: &'static str,
    pass: impl Fn(&Path) -> Result<Option<Duration>> + Send + 'static,
) {
    std::thread::spawn(move || {
        let mut rest: Option<(_, SystemTime, Option<SystemTime>)> = None;
        loop {
            let (revision, now) = (storage::revision(&store).ok(), SystemTime::now());
            if revision.is_none()
                || rest.is_none_or(|(seen, since, until)| {
                    seen != revision || now < since || until.is_some_and(|until| now >= until)
                })
            {
                rest = match pass(&store) {
                    Ok(wait) => wait.map(|wait| (revision, now, now.checked_add(wait))),
                    Err(error) => {
                        eprintln!("Agent Company could not {work}: {error}");
                        None
                    }
                };
            }
            std::thread::sleep(Duration::from_secs(seconds));
        }
    });
}
