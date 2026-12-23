use super::*;
use serde_json::json;

#[test]
fn a_new_rejection_changes_only_the_ready_attempt_basis() {
    use super::super::resume::reserve;
    let mut row = json!({"latest_report":null,"assessments":[]});
    assert_eq!(attempt_basis(&row), "");
    row["assessments"] = json!([{"verdict":"reject","report":"r1"}]);
    let claim = |store: &std::path::Path, t: &Value| {
        reserve(store, "task", attempt_basis(t), "seat", 1, &json!([])).unwrap()
    };
    let dir = tempfile::tempdir().unwrap();
    assert!(claim(dir.path(), &row).is_some());
    assert!(claim(dir.path(), &row).is_some());
    row["state"] = json!({"revision":2});
    assert_eq!(claim(dir.path(), &row), None);
    row["assessments"]
        .as_array_mut()
        .unwrap()
        .push(json!({"verdict":"reject","report":"r2"}));
    assert_eq!(attempt_basis(&row), "r2");
    assert!(claim(dir.path(), &row).is_some());
    assert_eq!(report_commit(&row), None);
    row["latest_report"] = json!("r3");
    assert_eq!(attempt_basis(&row), "r3");
}
