use super::{Duration, Path, fs, until};
use rustix::fs::{CWD, Mode, OFlags, mkfifoat, open};

pub(super) fn prepare(marker: &Path) {
    mkfifoat(CWD, marker, Mode::RUSR | Mode::WUSR).unwrap();
}

pub(super) fn snapshots(marker: &Path, child: &mut std::process::Child, count: usize) {
    for index in 0..count {
        let writer = until("snapshot reading upgrade marker", || {
            assert!(
                child.try_wait().unwrap().is_none(),
                "upgrade exited before read {index}"
            );
            open(marker, OFlags::WRONLY | OFlags::NONBLOCK, Mode::empty()).ok()
        });
        fs::remove_file(marker).unwrap();
        if index + 1 < count {
            prepare(marker);
        }
        std::thread::sleep(Duration::from_millis(850));
        drop(writer);
    }
}

#[test]
fn two_slow_snapshots_do_not_open_work() {
    let (w, _, origin, series) = super::prepare("noise");
    super::install(&w, 2, &origin);
    let row = super::latest(&series);
    assert!(row["ms"].as_f64().unwrap() < 825.0, "{row}");
    assert!(row["state"]["pending"].as_array().unwrap().is_empty());
    assert!(row["state"]["active"].is_null());
    assert_eq!(fs::read_to_string(series).unwrap().lines().count(), 2);
}
