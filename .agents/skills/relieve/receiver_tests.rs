use super::*;

pub fn cases() -> Result {
    let mut view = json!({
        "actor":"me","sessions":[{"engine":"codex","id":"me","provider_session":"thread"}],
        "main_brief":{"main_session":"me"},"owed_replies":[],
        "commissions":[{"role":"main","session":"me","id":"main","generation":2}],
        "threads":[{"route_role":"main","session":"me"}],
        "delivery":{"pending":[{"session":"me","count":8}],"attempts":[{"session":"me","hook":true}],
        "receivers":[{"session":"me","receiver":"approximate"}]}
    });
    let observation = inspect(&view, "me", "thread")?;
    assert_eq!(observation["unseen"], 0);
    assert_eq!(observation["pending"], 8);
    assert_eq!(observation["receiver"], "approximate");
    view["delivery"]["receivers"][0]["receiver"] = json!("unmatched");
    assert!(same_handoff(
        observation.clone(),
        inspect(&view, "me", "thread")?
    ));
    view["delivery"]["attempts"][0]["hook"] = json!(false);
    assert!(!same_handoff(observation, inspect(&view, "me", "thread")?));
    assert_eq!(inspect(&view, "me", "thread")?["unseen"], 1);
    assert!(inspect(&view, "me", "wrong").is_err());
    view["threads"][0]["session"] = Value::Null;
    assert!(inspect(&view, "me", "thread").is_err());
    view["threads"][0]["session"] = json!("me");
    view["commissions"][0]["session"] = json!("other");
    assert!(inspect(&view, "me", "thread").is_err());
    let shell = json!({"pane":"%1","agent":"shell"});
    stopped(std::slice::from_ref(&shell), "thread", "%1")?;
    assert!(stopped(&[], "thread", "%1").is_err());
    for id in [json!("thread"), Value::Null] {
        let pane = json!({"pane":"%2","agent":"codex","session_id":id,"state_approx":true});
        assert!(stopped(&[shell.clone(), pane], "thread", "%1").is_err());
    }
    let mut other = json!({"pane":"%2","agent":"codex","session_id":"different"});
    assert!(stopped(&[shell.clone(), other.clone()], "thread", "%1").is_err());
    other["state_approx"] = json!(true);
    assert!(stopped(&[shell.clone(), other.clone()], "thread", "%1").is_err());
    other["state_approx"] = json!(false);
    stopped(&[shell.clone(), other.clone()], "thread", "%1")?;
    other["session_id"] = json!("thread");
    assert!(stopped(&[shell, other], "thread", "%1").is_err());
    let store = tempfile::tempdir()?;
    let lock = guard(store.path())?;
    assert!(guard(store.path()).is_err());
    drop(lock);
    drop(guard(store.path())?);
    let dir = store.path().join("thread-writer-locks");
    fs::create_dir(&dir)?;
    assert!(!writer_busy(store.path(), "thread")?);
    let writer = fs::File::create(dir.join("thread.lock"))?;
    writer.try_lock()?;
    assert!(wait_for_writer(store.path(), "thread", Duration::ZERO).is_err());
    assert!(writer_busy(store.path(), "thread")?);
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1500));
        drop(writer);
    });
    let start = std::time::Instant::now();
    wait_for_writer(store.path(), "thread", Duration::from_secs(5))?;
    assert!(start.elapsed() >= Duration::from_secs(1));
    release.join().map_err(|_| "release thread panicked")?;
    wait_for_writer(store.path(), "thread", Duration::ZERO)?;
    let command = launch("thread");
    assert_eq!(command.get_program(), "codex");
    assert_eq!(
        command.get_args().collect::<Vec<_>>(),
        [
            "--no-daemon",
            "-c",
            r#"tui.terminal_title=["spinner","run-state","thread-id"]"#,
            "resume",
            "thread"
        ]
    );
    Ok(())
}
