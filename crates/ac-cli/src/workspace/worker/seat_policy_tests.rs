use super::*;
use serde_json::json;

fn task(id: &str, title: &str, requirements: &str) -> Value {
    json!({"id":id,"revisions":[{"title":title,"requirements":requirements}]})
}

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

#[test]
fn visible_screen_work_precedes_backend_work_and_boundary_words_do_not_match_ui() {
    let tasks = vec![
        task(
            "a-build",
            "Build require guide",
            "update build requirements",
        ),
        task("b-screen", "Phone screen", "change the board page at 390px"),
        task("c-backend", "Queue cleanup", "remove stale rows"),
        task(
            "d-web",
            "Web trial",
            "edit web/Screen.svelte and svelte components",
        ),
    ];
    let mut out: Vec<String> = tasks
        .iter()
        .map(|t| t["id"].as_str().unwrap().to_owned())
        .collect();
    sort_tasks(&mut out, &tasks);
    assert_eq!(out, ["b-screen", "d-web", "a-build", "c-backend"]);
    assert!(!visible_result("build require guide suite quick"));
    assert!(visible_result("사령관 화면에서 보이게 한다"));
    assert!(requires_linux(&task(
        "x",
        "Linux gate",
        "Run the Linux gate and Rust process tests"
    )));
    assert!(requires_linux(&task("x", "TLA model", "check TLA+")));
    assert!(requires_linux(&task("x", "Linux", "Verify on Linux")));
    assert!(requires_linux(&task(
        "x",
        "Isolated",
        "Run isolated Rust tests"
    )));
    assert!(!requires_linux(&task(
        "x",
        "Non-Linux build",
        "Fix the non-Linux xtask build"
    )));
    assert!(!requires_linux(&task(
        "x",
        "Docs",
        "cargo xtask docs-verify"
    )));
}

#[test]
fn task_priority_ties_keep_task_id_order() {
    let tasks = vec![task("z", "Backend", "data"), task("a", "Backend", "data")];
    let mut out = vec!["z".to_owned(), "a".to_owned()];
    sort_tasks(&mut out, &tasks);
    assert_eq!(out, ["a", "z"]);
}

#[test]
fn flat_seat_view_metadata_drives_priority_and_linux_capability() {
    let flat = |id: &str, title: &str, requirements: &str| json!({"id":id,"title":title,"requirements":requirements});
    let tasks = vec![
        flat("a", "Queue", "remove rows"),
        flat("b", "Screen", "change the board page"),
    ];
    let mut out = vec!["a".to_owned(), "b".to_owned()];
    sort_tasks(&mut out, &tasks);
    assert_eq!(out, ["b", "a"]);
    assert!(requires_linux(&flat("c", "Linux", "Run Linux gate")));
}
