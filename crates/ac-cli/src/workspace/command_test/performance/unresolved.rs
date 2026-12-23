use super::*;
use crate::success;

#[test]
fn an_unresolved_incident_waits_for_its_main_and_is_not_picked_up_by_a_seat() {
    let (mut w, mission, origin, series) = prepare("unresolved");
    let mut baseline = latest(&series);
    baseline["first_ms"] = json!(550);
    fs::write(&series, baseline.to_string()).unwrap();
    install(&w, 5, &origin);
    let slow = latest(&series);
    let task = format!("ws-state-build-{}", slow["id"].as_str().unwrap());
    let log_path = w.directory.path().join("server.stderr");
    let drained = || {
        until("performance receipts", || {
            let log = fs::read_to_string(&log_path).unwrap_or_default();
            assert!(
                !log.contains("could not deliver installation evidence"),
                "{log}"
            );
            (latest(&series)["state"]["pending"] == json!([])).then_some(())
        });
    };
    let pickup = |view: &Value, holder: &str| {
        let notices: Vec<_> = view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| {
                c["actor"] == "controller" && c["id"].as_str().unwrap().starts_with("premortem-")
            })
            .collect();
        assert_eq!(notices.len(), 1, "{notices:?}");
        assert_eq!(notices[0]["thread"], task);
        let recipients: Vec<_> = view["delivery"]["pending"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["thread"] == task)
            .map(|p| (&p["session"], &p["count"]))
            .collect();
        assert_eq!(recipients, [(&json!(holder), &json!(1))]);
        notices[0]["id"].clone()
    };
    let turn = |view: &Value, id: &str| {
        view["goals"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|g| g["pulse"]["turns"].as_array().unwrap())
            .find(|t| t["task"] == id)
            .unwrap()
            .clone()
    };
    w.start();
    drained();
    let opened = w.show();
    let notice = pickup(&opened, "worker-a");
    assert!(turn(&opened, &origin)["who"].is_null());
    w.apply(
        "change",
        "commander",
        json!({"operation":"cancel","task":origin,
        "expected":w.basis_for(&origin),"reason":"The original measurement work is obsolete."}),
    );
    w.apply("rotate", "worker-b", binding(1, "worker-b"));
    assert_eq!(pickup(&w.show(), "worker-b"), notice);
    w.stop();

    install(&w, 5, &origin);
    let repeated = latest(&series)["id"].as_str().unwrap().to_owned();
    install_confirmation(&w, &[], 0, 0, &origin);
    let queued = latest(&series);
    let root = w.directory.path();
    fs::write(root.join("agents.json"), "[]").unwrap();
    fs::write(root.join("seat-enabled"), "").unwrap();
    fs::write(root.join("resume-enabled"), "").unwrap();
    w.start();
    w.apply("automatic","commander",json!({"operation":"seat_loop","enabled":true,"skip":[],"reason":"Check automatic pickup","expected":0}));
    drained();
    let next = series.with_extension("next");
    fs::write(&next, queued.to_string()).unwrap();
    fs::rename(next, &series).unwrap();
    drained();
    assert_eq!(latest(&series)["state"]["active"]["id"], slow["id"]);
    let checked = until("seat loop checks ready work", || {
        w.show()["seat"]["reason"].as_str().map(str::to_owned)
    });
    assert!(checked.starts_with("ready_blocked: 1 ready"), "{checked}");
    let view = success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "show", &w.endpoint])
            .arg(w.credential("worker-b"))
            .output()
            .unwrap(),
    );
    let tasks = view["journal"]["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 2);
    let work = tasks.iter().find(|t| t["id"] == task).unwrap();
    assert_eq!(work["mission"], mission);
    assert_eq!(work["reference"], format!("ac:thread:{origin}"));
    assert_eq!(work["state"]["phase"], "ready");
    assert_eq!(work["assessments"], json!([]));
    assert_eq!(work["revisions"][0]["consumer"], "worker-a");
    assert!(
        work["revisions"][0]["requirements"]
            .as_str()
            .unwrap()
            .contains("550.000 ms")
    );
    assert!(
        view["threads"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["id"] == task && t["session"] == "worker-b")
    );
    let comments: Vec<_> = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["thread"] == task)
        .collect();
    assert_eq!(comments.len(), 3);
    let asked = |c: &&&Value| {
        c["body"]
            .as_str()
            .unwrap()
            .contains("the incident stays open")
    };
    assert_eq!(comments.iter().filter(asked).count(), 1);
    let persisting = comments.iter().filter(|c| {
        let body = c["body"].as_str().unwrap();
        body.contains("Regression persists") && body.contains(&repeated)
    });
    assert_eq!(persisting.count(), 1);
    let current = turn(&view, &task);
    assert_eq!(current["who"], "worker-b");
    assert_eq!(current["main"], true);
    assert_eq!(pickup(&w.show(), "worker-b"), notice);
    super::super::premortem::sample(&mut w, 1);
    let sample = super::super::premortem::sample(&mut w, 2);
    assert_eq!(
        sample["checks"]
            .as_object()
            .unwrap()
            .values()
            .find(|c| c["task"] == task)
            .unwrap()["notice"],
        notice
    );
    assert_eq!(pickup(&w.show(), "worker-b"), notice);
    w.apply(
        "own-incident",
        "worker-b",
        json!({"operation":"take","task":task,"expected":w.basis_for(&task)}),
    );
    assert!(
        !w.show()["delivery"]["pending"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["thread"] == task)
    );
}
