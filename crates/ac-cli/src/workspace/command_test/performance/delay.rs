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
            // Without CLOEXEC a child spawned by a parallel test keeps a writer, and the
            // reader never sees the end of this snapshot read.
            let flags = OFlags::WRONLY | OFlags::NONBLOCK | OFlags::CLOEXEC;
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

#[test]
fn legacy_baseline_opening_uses_the_median_after_a_fast_first_read() {
    let (mut w, _, origin, series) = super::prepare("transition");
    let delays = [500, 1000, 1000, 1000, 1000].map(Duration::from_millis);
    super::install_with_delays(&w, &delays, &origin);
    let row = super::latest(&series);
    assert!(row["ms"].as_f64().unwrap() > 825.0, "{row}");
    let pending = row["state"]["pending"].as_array().unwrap();
    assert_eq!(pending.len(), 1, "{row}");
    assert_eq!(pending[0]["ms"], row["ms"], "{row}");
    assert_eq!(pending[0]["baseline"]["ms"], 550.0, "{row}");
    assert_eq!(pending[0]["recovered"], false, "{row}");
    assert!(row["state"]["active"].is_object(), "{row}");
    assert_eq!(row["state"]["active"]["opened_by_median"], true, "{row}");
    for (index, delays, recovered) in [(1, &delays[..], false), (2, &[][..], true)] {
        super::install_with_delays(&w, delays, &origin);
        let next = super::latest(&series);
        let pending = next["state"]["pending"].as_array().unwrap();
        assert_eq!(pending.len(), index + 1, "{next}");
        assert_eq!(pending[index]["ms"], next["ms"], "{next}");
        assert_eq!(pending[index]["baseline"]["id"], row["id"], "{next}");
        assert_eq!(pending[index]["recovered"], recovered, "{next}");
        assert_eq!(next["state"]["active"].is_null(), recovered, "{next}");
    }
    w.start();
    crate::delivery::until("legacy transition regression opens work", || {
        (super::latest(&series)["state"]["pending"] == serde_json::json!([])).then_some(())
    });
    let view = w.show();
    let task = format!("ws-state-build-{}", row["id"].as_str().unwrap());
    let work = view["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task)
        .unwrap();
    assert_eq!(work["reference"], format!("ac:thread:{origin}"));
    for label in ["Regression persists", "Recovery measurement"] {
        let count = view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["thread"] == task && c["body"].as_str().unwrap().starts_with(label))
            .count();
        assert_eq!(count, 1, "{label}");
    }
}
