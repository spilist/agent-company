use super::{Duration, Path, fs, until};
use rustix::fs::{CWD, Mode, OFlags, mkfifoat, open};

pub(super) fn prepare(marker: &Path) {
    mkfifoat(CWD, marker, Mode::RUSR | Mode::WUSR).unwrap();
}

pub(super) fn snapshots(marker: &Path, child: &mut std::process::Child, delays: &[Duration]) {
    for (index, delay) in delays.iter().enumerate() {
        let writer = until("snapshot reading upgrade marker", || {
            assert!(
                child.try_wait().unwrap().is_none(),
                "upgrade exited before read {index}"
            );
            let closed_in_spawned_children = OFlags::CLOEXEC;
            let flags = OFlags::WRONLY | OFlags::NONBLOCK | closed_in_spawned_children;
            open(marker, flags, Mode::empty()).ok()
        });
        fs::remove_file(marker).unwrap();
        if index + 1 < delays.len() {
            prepare(marker);
        }
        std::thread::sleep(*delay);
        drop(writer);
    }
}
