use super::*;

#[test]
fn a_recovery_stored_without_its_comparison_keeps_the_incident_open() {
    let (mut w, _, origin, series) = prepare("legacy");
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
    let seen = |w: &Workspace, label: &str| {
        let view = w.show();
        let tasks = view["journal"]["tasks"].as_array().unwrap();
        let work = tasks.iter().find(|t| t["id"] == task).unwrap();
        let comments = view["comments"].as_array().unwrap().iter();
        let count = comments
            .filter(|c| c["thread"] == task && c["body"].as_str().unwrap().contains(label))
            .count();
        (work["state"]["phase"].clone(), count)
    };
    w.start();
    drained();
    assert_eq!(seen(&w, "Recovery").0, "ready");
    w.stop();

    let id = "c".repeat(32);
    let mut baseline = slow["state"]["active"].clone();
    let fields = [
        "median",
        "opened_by_median",
        "origin",
        "id",
        "rev",
        "ms",
        "at",
    ];
    baseline
        .as_object_mut()
        .unwrap()
        .retain(|key, _| fields.contains(&key.as_str()));
    let mut stored = slow.clone();
    stored.as_object_mut().unwrap().remove("build");
    (stored["id"], stored["ms"]) = (json!(id), json!(560.0));
    stored["state"] = json!({"paused":false,"active":null,"deferred":null,"retries":[],
        "retry_overflow":false,"overflow_paused":false,"overflow_pending":false,
        "overflow_origin":null,"overflow_first":null,
        "pending":[{"id":id,"rev":slow["rev"],"at":slow["at"],"ms":560.0,
            "baseline":baseline,"recovered":true}]});
    for _ in ["first delivery", "comment sent, series not yet updated"] {
        fs::write(&series, format!("{stored}\n")).unwrap();
        w.start();
        drained();
        assert_eq!(seen(&w, "the incident stays open"), (json!("ready"), 1));
        assert_eq!(seen(&w, "Recovery confirmed").1, 0);
        assert_eq!(latest(&series)["state"]["active"]["id"], slow["id"]);
        w.stop();
    }

    install(&w, 0, &origin);
    w.start();
    drained();
    assert_eq!(seen(&w, "Recovery confirmed"), (json!("cancelled"), 1));
    assert!(latest(&series)["state"]["active"].is_null());
}

#[test]
fn a_paired_recovery_leaves_a_taken_task_to_main() {
    left_to_main("taken");
}

#[test]
fn a_paired_recovery_of_another_release_leaves_the_task_to_main() {
    left_to_main("another release");
}

#[test]
fn a_paired_recovery_before_an_unmeasured_install_leaves_the_task_to_main() {
    left_to_main("unmeasured release");
}

fn left_to_main(case: &str) {
    let (mut w, _, origin, series) = prepare("narrow");
    install(&w, 5, &origin);
    let task = format!("ws-state-build-{}", latest(&series)["id"].as_str().unwrap());
    w.start();
    let drained = || {
        until("performance receipts", || {
            (latest(&series)["state"]["pending"] == json!([])).then_some(())
        });
    };
    drained();
    if case == "taken" {
        let take = json!({"operation":"take","task":task,"expected":w.basis_for(&task)});
        w.apply("hold-incident", "worker-a", take);
    }
    w.stop();
    install(&w, 0, &origin);
    let recovery = latest(&series)["state"]["pending"][0].clone();
    assert_eq!(recovery["paired"], true, "{case}");
    match case {
        "another release" => {
            fs::write(w.store.join("runtime/current/revision"), "newer").unwrap();
        }
        "unmeasured release" => {
            let pending = json!({"rev":recovery["rev"],"at":1,"id":"d".repeat(32)});
            fs::write(
                w.store.join("evidence/perf-pending.json"),
                pending.to_string(),
            )
            .unwrap();
        }
        _ => (),
    }
    w.start();
    drained();
    let view = w.show();
    let tasks = view["journal"]["tasks"].as_array().unwrap();
    let work = tasks.iter().find(|t| t["id"] == task).unwrap();
    let phase = if case == "taken" { "running" } else { "ready" };
    assert_eq!(work["state"]["phase"], phase, "{case}");
    let said = view["comments"].as_array().unwrap().iter().filter(|c| {
        let body = c["body"].as_str().unwrap();
        c["thread"] == task && body.contains("stays open for main to decide")
    });
    assert_eq!(said.count(), 1, "{case}");
}
