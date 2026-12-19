use super::*;

#[test]
fn shared_slowdown_does_not_open_state_build_work() {
    let (w, _, origin, series) = prepare("contention");
    install_confirmation(&w, 850, 850, 850, &origin);
    let row = latest(&series);
    assert_eq!(row["build"]["confirmation"]["reproduced"], false, "{row}");
    assert!(row["state"]["active"].is_null(), "{row}");
    assert_eq!(row["state"]["pending"], json!([]), "{row}");
}

#[test]
fn missing_previous_release_is_unconfirmed_not_an_installation_failure() {
    let (w, _, origin, series) = prepare("unconfirmed");
    fs::remove_file(w.store.join("runtime/current")).unwrap();
    install(&w, 850, &origin);
    let row = latest(&series);
    assert!(row["build"].get("confirmation").is_none(), "{row}");
    assert!(row["state"]["active"].is_null(), "{row}");
    assert_eq!(row["state"]["pending"], json!([]), "{row}");
}
