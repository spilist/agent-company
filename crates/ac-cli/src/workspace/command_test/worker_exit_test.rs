use super::*;
use std::os::unix::fs::PermissionsExt;

fn pass_raw(w: &Workspace) -> Value {
    let (store, key) = (w.store.to_str().unwrap(), w.credential(STARTER));
    let args = ["pass", store, &w.endpoint, key.to_str().unwrap(), "w5"];
    let output = worker(w, "", &args).output().unwrap();
    let standing: Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
    standing
}

fn taken_and_reported(
    w: &Workspace,
    stand: &Overlord,
    root: &std::path::Path,
    home: &str,
    files: &str,
) -> std::process::Child {
    let (project, bin) = (root.join("project"), root.join("bin"));
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    git(&project, &["init", "--quiet"]);
    git(
        &project,
        &["commit", "--quiet", "--allow-empty", "--message", "First"],
    );
    std::fs::write(bin.join("codex"), AGENT).unwrap();
    std::fs::set_permissions(bin.join("codex"), PermissionsExt::from_mode(0o755)).unwrap();
    w.apply("request", "commander", json!({"operation":"open","title":"Note","body":"Write a note","requirements":"A note exists.","consumer":"commander"}));
    w.apply("other", "commander", json!({"operation":"discuss","target":{"kind":"task","id":TASK},"body":"Another discussion","session":null}));
    register_starter(w);
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("z-manage", "commander", json!({"operation":"grant","session":STARTER,"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"The starter manages this task"}));
    w.apply("main-commission", "commander", json!({"operation":"commission","role":"main","sessions":[STARTER],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":w.show()["comments"][0]["source"],"reason":"Main owns returned conversations"}));
    w.apply("main-bind", STARTER, json!({"operation":"bind","commission":"main-commission","generation":0,"session":STARTER,"reason":"Main is active","evidence":[{"reference":"fixture","observation":"Main is registered"}]}));
    let listed =
        |agent: &str, state: &str, facts: Value| pane("%5", agent, "thread-9", state, facts);
    let mut shell_facts = json!({"session_id":null,"pid":77,"started":5,"cwd":home});
    shell_facts["pane"] = json!("%5");
    stand.set(vec![listed("shell", "running", shell_facts)]);
    let started = begin(w, "w5", "codex", "%1").output().unwrap();
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    let entered = worker(w, "%5", &["enter", "w5"]).spawn().unwrap();
    let child = until("the agent mark", || {
        std::fs::read_to_string(format!("{files}/agent"))
            .ok()?
            .parse::<u64>()
            .ok()
    });
    let agent_facts = json!({"pid":child,"started":6,"cwd":home,"task":{"finished_at":9}});
    stand.set(vec![listed("codex", "working", agent_facts.clone())]);
    let _ = pass(w);
    assert!(
        w.credential("w5").exists(),
        "worker credential exists after register pass"
    );
    w.apply(
        "take",
        "w5",
        json!({"operation":"take","task":TASK,"expected":w.basis()}),
    );
    w.apply("report", "w5", json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":"ws-take","summary":"Done.","evidence":[{"reference":"fixture","observation":"Seen."}]}));
    stand.set(vec![listed("codex", "idle", agent_facts)]);
    entered
}

fn has_condition(w: &Workspace, subject: &str) -> bool {
    w.show()["conditions"].as_array().is_some_and(|conditions| {
        conditions
            .iter()
            .any(|c| c["subject"] == json!(subject) && c["level"] == json!("attention"))
    })
}

fn condition(w: &Workspace, subject: &str) -> Value {
    w.show()["conditions"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|c| c["subject"] == json!(subject))
        .cloned()
        .unwrap_or(Value::Null)
}

#[test]
fn three_refused_exits_show_once_on_the_board_then_success_clears_it() {
    let (w, stand, root) = fixture();
    let slot = format!("{}/slots/1", root.display());
    let home = slot.clone();
    let files = format!("{home}/tree/.worker/.ac");
    let mut entered = taken_and_reported(&w, &stand, &root, &home, &files);
    stand.answers(Some((409, "agent input is not clear")));
    let first = pass_raw(&w);
    assert_eq!(
        first["act"],
        json!("exit"),
        "first refusal retries silently"
    );
    assert!(
        !has_condition(&w, "Worker w5 exit blocked"),
        "no board row before the bound"
    );
    let second = pass_raw(&w);
    assert_eq!(second["act"], json!("exit"));
    assert!(
        !has_condition(&w, "Worker w5 exit blocked"),
        "no board row at two refusals"
    );
    let third = pass_raw(&w);
    assert_eq!(
        third["act"],
        json!("look"),
        "third refusal keeps trying and shows once"
    );
    assert!(
        has_condition(&w, "Worker w5 exit blocked"),
        "board shows the block once"
    );
    assert!(
        condition(&w, "Worker w5 exit blocked")["summary"]
            .as_str()
            .is_some_and(|s| s.contains("%5") && s.contains("not confirmed empty")),
        "board names the pane and the action for this refusal: {}",
        condition(&w, "Worker w5 exit blocked")
    );
    let fourth = pass_raw(&w);
    assert_eq!(fourth["act"], json!("look"));
    let binding = w.show();
    let subjects: Vec<_> = binding["conditions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["subject"] == json!("Worker w5 exit blocked"))
        .collect();
    assert_eq!(subjects.len(), 1, "repeat passes do not duplicate the row");
    stand.answers(None);
    let success = pass_raw(&w);
    assert_eq!(success["act"], json!("exit"));
    assert!(
        std::path::Path::new(&files).join("exit").exists(),
        "successful type writes the exit mark"
    );
    assert!(
        !has_condition(&w, "Worker w5 exit blocked"),
        "success clears the board row"
    );
    // The reason-change reset: a different refusal starts the count again.
    std::fs::remove_file(format!("{files}/exit")).unwrap();
    stand.answers(Some((409, "agent state is unknown")));
    let changed = pass_raw(&w);
    assert_eq!(
        changed["act"],
        json!("exit"),
        "reason change retries silently again"
    );
    assert!(
        !has_condition(&w, "Worker w5 exit blocked"),
        "a new reason clears the old row until its own bound"
    );
    stand.answers(None);
    let retry = pass_raw(&w);
    assert_eq!(retry["act"], json!("exit"));
    std::fs::write(format!("{home}/go"), "").unwrap();
    let _ = entered.wait();
}

#[test]
fn a_never_taken_rested_worker_closes_without_a_report() {
    let (w, stand, root) = fixture();
    let slot = format!("{}/slots/1", root.display());
    let home = slot.clone();
    let files = format!("{home}/tree/.worker/.ac");
    let (project, bin) = (root.join("project"), root.join("bin"));
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    git(&project, &["init", "--quiet"]);
    git(
        &project,
        &["commit", "--quiet", "--allow-empty", "--message", "First"],
    );
    std::fs::write(bin.join("codex"), AGENT).unwrap();
    std::fs::set_permissions(bin.join("codex"), PermissionsExt::from_mode(0o755)).unwrap();
    w.apply("request", "commander", json!({"operation":"open","title":"Note","body":"Write a note","requirements":"A note exists.","consumer":"commander"}));
    w.apply("other", "commander", json!({"operation":"discuss","target":{"kind":"task","id":TASK},"body":"Another discussion","session":null}));
    register_starter(&w);
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("z-manage", "commander", json!({"operation":"grant","session":STARTER,"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"The starter manages this task"}));
    w.apply("main-commission", "commander", json!({"operation":"commission","role":"main","sessions":[STARTER],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":w.show()["comments"][0]["source"],"reason":"Main owns returned conversations"}));
    w.apply("main-bind", STARTER, json!({"operation":"bind","commission":"main-commission","generation":0,"session":STARTER,"reason":"Main is active","evidence":[{"reference":"fixture","observation":"Main is registered"}]}));
    let listed =
        |agent: &str, state: &str, facts: Value| pane("%5", agent, "thread-9", state, facts);
    let mut shell_facts = json!({"session_id":null,"pid":77,"started":5,"cwd":home});
    shell_facts["pane"] = json!("%5");
    stand.set(vec![listed("shell", "running", shell_facts.clone())]);
    let started = begin(&w, "w5", "codex", "%1").output().unwrap();
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    let mut entered = worker(&w, "%5", &["enter", "w5"]).spawn().unwrap();
    let child = until("the agent mark", || {
        std::fs::read_to_string(format!("{files}/agent"))
            .ok()?
            .parse::<u64>()
            .ok()
    });
    let agent_facts = json!({"pid":child,"started":6,"cwd":home,"task":{"finished_at":9}});
    stand.set(vec![listed("codex", "working", agent_facts.clone())]);
    let _ = pass(&w);
    // Never taken, now rested idle: pass must type exit with no report.
    stand.set(vec![listed("codex", "idle", agent_facts)]);
    stand.answers(None);
    let exit_first = pass_raw(&w);
    assert_eq!(
        exit_first["standing"],
        json!("finished"),
        "never-taken rested is finished"
    );
    assert_eq!(exit_first["act"], json!("exit"));
    assert!(std::path::Path::new(&files).join("exit").exists());
    std::fs::write(format!("{home}/go"), "").unwrap();
    let _ = entered.wait();
    stand.set(vec![pane(
        "%5",
        "shell",
        "thread-9",
        "running",
        shell_facts,
    )]);
    let closed = pass_raw(&w);
    assert_eq!(closed["act"], json!("close"));
    stand.set(vec![]);
    let released = pass_raw(&w);
    assert_eq!(released["act"], json!("release"));
    assert!(!std::path::Path::new(&files).exists());
}

#[test]
fn a_live_agent_in_the_slot_directory_blocks_release() {
    let (w, stand, root) = fixture();
    let slot = format!("{}/slots/1", root.display());
    let home = slot.clone();
    let files = format!("{home}/tree/.worker/.ac");
    let mut entered = taken_and_reported(&w, &stand, &root, &home, &files);
    // Finish the close steps: exit, then ended/close.
    stand.answers(None);
    let exit_first = pass_raw(&w);
    assert_eq!(exit_first["act"], json!("exit"));
    std::fs::write(format!("{home}/go"), "").unwrap();
    // entered is held inside taken_and_reported; agent exits within the script loop.
    let shell_facts = json!({"session_id":null,"pid":77,"started":5,"cwd":home,"pane":"%5"});
    stand.set(vec![pane(
        "%5",
        "shell",
        "thread-9",
        "running",
        shell_facts.clone(),
    )]);
    let ended = pass_raw(&w);
    assert_eq!(ended["act"], json!("close"));
    // A foreign live agent is now in the slot directory and blocks release.
    let foreign = json!({"pid":99,"started":7,"cwd":home,"task":{"finished_at":9}});
    stand.set(vec![
        pane("%9", "codex", "other-session", "idle", foreign.clone()),
        pane("%5", "shell", "thread-9", "running", shell_facts),
    ]);
    // The pane is gone for our worker? keep ours gone so standing is released.
    stand.set(vec![pane("%9", "codex", "other-session", "idle", foreign)]);
    let blocked = pass_raw(&w);
    assert_eq!(blocked["act"], json!("look"), "live agent blocks release");
    assert!(
        has_condition(&w, "Worker w5 live agent in slot"),
        "board names the live agent"
    );
    assert!(
        std::path::Path::new(&files).exists(),
        "slot stays held while live"
    );
    assert!(w.credential("w5").exists(), "credential stays while live");
    // Remove the foreign agent; the next pass releases and clears the row.
    stand.set(vec![]);
    let released = pass_raw(&w);
    assert_eq!(
        released["act"],
        json!("release"),
        "release proceeds once clear"
    );
    assert!(
        !has_condition(&w, "Worker w5 live agent in slot"),
        "release clears the live row"
    );
    let _ = entered.wait();
    assert!(
        !std::path::Path::new(&files).exists(),
        "worker record removed on release"
    );
}

#[test]
fn same_block_after_clear_shows_again_and_throttles() {
    let (w, stand, root) = fixture();
    let slot = format!("{}/slots/1", root.display());
    let home = slot.clone();
    let files = format!("{home}/tree/.worker/.ac");
    let mut entered = taken_and_reported(&w, &stand, &root, &home, &files);
    let subject = "Worker w5 exit blocked";
    stand.answers(Some((409, "agent input is not clear")));
    let _ = pass_raw(&w);
    let _ = pass_raw(&w);
    assert_eq!(pass_raw(&w)["act"], json!("look"));
    let first_seen = condition(&w, subject)["observed_at"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    assert!(!first_seen.is_empty(), "blocked row carries observed_at");
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let rows_before: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM workspace_requests WHERE request LIKE '%exit-blocked%'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(rows_before >= 1, "blocked pass wrote a requests row");
    let fourth = pass_raw(&w);
    assert_eq!(fourth["act"], json!("look"));
    let refreshed = condition(&w, subject)["observed_at"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    assert_eq!(
        refreshed, first_seen,
        "a fresh repeat pass does not republish"
    );
    let rows_after: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM workspace_requests WHERE request LIKE '%exit-blocked%'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        rows_after, rows_before,
        "a fresh repeat pass writes no new row"
    );
    db.execute(
        "UPDATE workspace_readings SET observed_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-1900 seconds') WHERE subject='Worker w5 exit blocked'",
        [],
    )
    .unwrap();
    let fifth = pass_raw(&w);
    assert_eq!(fifth["act"], json!("look"));
    let aged = condition(&w, subject)["observed_at"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    assert!(
        aged > first_seen,
        "an aged row refreshes before it can go stale"
    );
    let rows_aged: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM workspace_requests WHERE request LIKE '%exit-blocked%'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(rows_aged, rows_before + 1, "an aged row writes one new row");
    stand.answers(None);
    assert_eq!(pass_raw(&w)["act"], json!("exit"));
    assert!(
        !has_condition(&w, subject),
        "success clears the blocked row"
    );
    std::fs::remove_file(format!("{files}/exit")).unwrap();
    stand.answers(Some((409, "agent input is not clear")));
    let _ = pass_raw(&w);
    let _ = pass_raw(&w);
    assert_eq!(pass_raw(&w)["act"], json!("look"));
    assert!(
        has_condition(&w, subject),
        "the same block after a clear shows again"
    );
    let _ = std::fs::remove_file(format!("{files}/exit"));
    stand.answers(Some((409, "agent state is unknown")));
    assert_eq!(pass_raw(&w)["act"], json!("exit"));
    assert!(
        !has_condition(&w, subject),
        "a new reason clears the old row"
    );
    let _ = pass_raw(&w);
    assert_eq!(pass_raw(&w)["act"], json!("look"));
    assert!(
        condition(&w, subject)["summary"]
            .as_str()
            .is_some_and(|s| s.contains("Wait for overlord to report the state of pane %5")),
        "the new reason shows its own action"
    );
    let _ = std::fs::remove_file(format!("{files}/exit"));
    stand.answers(Some((409, "agent input is not clear")));
    assert_eq!(pass_raw(&w)["act"], json!("exit"));
    assert!(
        !has_condition(&w, subject),
        "flapping back clears the row until its bound"
    );
    let _ = pass_raw(&w);
    assert_eq!(pass_raw(&w)["act"], json!("look"));
    assert!(
        condition(&w, subject)["summary"]
            .as_str()
            .is_some_and(|s| s.contains("not confirmed empty")),
        "flapping back shows the first reason again"
    );
    stand.answers(None);
    assert_eq!(pass_raw(&w)["act"], json!("exit"));
    std::fs::write(format!("{home}/go"), "").unwrap();
    let _ = entered.wait();
}

#[test]
fn a_worker_that_leaves_the_waiting_path_clears_its_blocked_row() {
    let (w, stand, root) = fixture();
    let slot = format!("{}/slots/1", root.display());
    let home = slot.clone();
    let files = format!("{home}/tree/.worker/.ac");
    let mut entered = taken_and_reported(&w, &stand, &root, &home, &files);
    let subject = "Worker w5 exit blocked";
    stand.answers(Some((409, "agent input is not clear")));
    let _ = pass_raw(&w);
    let _ = pass_raw(&w);
    assert_eq!(pass_raw(&w)["act"], json!("look"));
    assert!(has_condition(&w, subject), "blocked row shows");
    let child = std::fs::read_to_string(format!("{files}/agent"))
        .unwrap()
        .parse::<u64>()
        .unwrap();
    let busy = json!({"pid":child,"started":6,"cwd":home,"task":{"finished_at":9}});
    stand.set(vec![pane("%5", "codex", "thread-9", "working", busy)]);
    let left = pass_raw(&w);
    assert_ne!(
        left["act"],
        json!("exit"),
        "busy agent leaves the exit path"
    );
    assert!(
        !has_condition(&w, subject),
        "leaving the exit path clears the ghost row"
    );
    assert!(!std::path::Path::new(&files).join("exit-refusals").exists());
    std::fs::write(format!("{home}/go"), "").unwrap();
    let _ = entered.wait();
}

#[test]
fn live_blocked_pass_writes_no_extra_rows() {
    let (w, stand, root) = fixture();
    let slot = format!("{}/slots/1", root.display());
    let home = slot.clone();
    let files = format!("{home}/tree/.worker/.ac");
    let mut entered = taken_and_reported(&w, &stand, &root, &home, &files);
    stand.answers(None);
    let _ = pass_raw(&w);
    std::fs::write(format!("{home}/go"), "").unwrap();
    let shell_facts = json!({"session_id":null,"pid":77,"started":5,"cwd":home,"pane":"%5"});
    stand.set(vec![pane(
        "%5",
        "shell",
        "thread-9",
        "running",
        shell_facts,
    )]);
    assert_eq!(pass_raw(&w)["act"], json!("close"));
    let foreign = json!({"pid":99,"started":7,"cwd":home,"task":{"finished_at":9}});
    stand.set(vec![pane("%9", "codex", "other-session", "idle", foreign)]);
    assert_eq!(pass_raw(&w)["act"], json!("look"));
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let before: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM workspace_requests WHERE request LIKE '%live-agent%'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(before >= 1, "live pass wrote a requests row");
    assert_eq!(pass_raw(&w)["act"], json!("look"));
    let after: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM workspace_requests WHERE request LIKE '%live-agent%'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(after, before, "fresh live repeat writes no new row");
    let _ = entered.wait();
}
