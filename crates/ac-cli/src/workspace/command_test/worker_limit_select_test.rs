use super::*;

#[test]
fn a_start_names_its_blocker_and_a_failed_entry_ends_before_a_retry_opens_the_free_model() {
    let (w, stand, root) = world();
    let login = root.join(".local/share/opencode");
    fs::remove_file(login.join("opencode.db")).unwrap();
    let key = json!({"opencode-go":{"key":"account-private"}});
    fs::write(login.join("auth.json"), key.to_string()).unwrap();
    let settings = |expected: u64, change: Value| {
        let mut command = json!({"operation":"seat_loop","enabled":false,"skip":[],"reason":"Fixture","expected":expected});
        command.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());
        w.apply(&format!("settings-{expected}"), "commander", command);
    };
    settings(0, json!({"models":{"opencode":[]}}));
    refused(automatic(&w), "OpenCode is unavailable");
    let agents = root.join(".config/agent-company/worker-agents.json");
    fs::create_dir_all(agents.parent().unwrap()).unwrap();
    let another = json!([{"agent":"opencode","account":"go:another","enabled":true}]);
    fs::write(&agents, another.to_string()).unwrap();
    refused(automatic(&w), "disabled or its login does not match");
    fs::remove_file(&agents).unwrap();
    settings(1, json!({"skip":["opencode"]}));
    refused(automatic(&w), "OpenCode is skipped");
    assert!(stand.posts(201).is_empty());

    settings(2, json!({"models":{"opencode":["opencode/custom-free","opencode-go/custom"]}}));
    let tree = root.join("slots/1/tree");
    let files = tree.join(".worker/.ac");
    stand.set(vec![shell(&tree)]);
    succeeded(automatic(&w).output().unwrap());
    let record = files.join("worker.json");
    assert_eq!(read_json(&record)["account_binding"]["opencode_db"], false);
    fs::write(root.join("stop-opencode"), "").unwrap();
    mode(&record, 0o444);
    refused(worker(&w, "%5", &["enter", "w5"]), "Permission denied");
    let status = fs::read_to_string(files.join("status")).unwrap();
    assert!(status.starts_with("not started: "), "{status}");
    assert!(!files.join("entered").exists());

    mode(&record, 0o644);
    succeeded(worker(&w, "%5", &["enter", "w5"]).output().unwrap());
    let seen = fs::read_to_string(tree.join(".worker/seen")).unwrap();
    assert!(seen.contains("--model\nopencode/custom-free\n"), "{seen}");
}
