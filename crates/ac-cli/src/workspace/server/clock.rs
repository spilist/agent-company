use crate::{storage, workspace::Result};
use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

pub(super) fn every(
    seconds: u64,
    store: PathBuf,
    work: &'static str,
    mut pass: impl FnMut(&Path) -> Result<Option<Duration>> + Send + 'static,
) {
    std::thread::spawn(move || {
        let mut rest: Option<(_, SystemTime, Option<SystemTime>)> = None;
        let mut last_error = None;
        loop {
            let (revision, now) = (storage::revision(&store).ok(), SystemTime::now());
            if revision.is_none()
                || rest.is_none_or(|(seen, since, until)| {
                    seen != revision || now < since || until.is_some_and(|until| now >= until)
                })
            {
                rest = match pass(&store) {
                    Ok(wait) => {
                        last_error = None;
                        wait.map(|wait| (revision, now, now.checked_add(wait)))
                    }
                    Err(error) => {
                        let message = error.to_string();
                        if last_error.as_ref() != Some(&message) {
                            eprintln!("Agent Company could not {work}: {message}");
                            last_error = Some(message);
                        }
                        None
                    }
                };
            }
            std::thread::sleep(Duration::from_secs(seconds));
        }
    });
}

pub(super) fn landing(root: &Path) {
    let mut last_hold = None;
    every(
        2,
        root.to_owned(),
        "integrate reported work",
        move |store| super::super::landing::supervisor::configured(store, &mut last_hold),
    );
}

pub(super) fn delivery(root: &Path, overlord: Option<String>, endpoint: String) {
    for (primary, work) in [
        (true, "deliver main input"),
        (false, "deliver worker input"),
    ] {
        let base = overlord.clone();
        let local = endpoint.clone();
        every(2, root.to_owned(), work, move |store| {
            super::super::delivery::tick(store, base.as_deref(), &local, primary)
        });
    }
}
