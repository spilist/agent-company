//! Seat ticks with a free slot and nothing to start: what they record and what starts after or by hand.

use super::*;

#[test]
fn a_held_task_starts_on_release_without_the_board_read_while_held() {
    discovery::pickup_with("codex", false, |w, stand| {
        let threads: Vec<String> = w.show()["threads"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["target"] == json!({"kind":"task","id":TASK}))
            .map(|t| t["id"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(threads.len(), 2, "the request and another discussion");
        let hold = |i: usize| {
            w.apply(
                &format!("hold-{i}"),
                "commander",
                json!({"operation":"hold","thread":threads[i],"seconds":600,"reason":"Wait for the gate"}),
            );
        };
        // With one conversation free the journal cannot rule the task out, so the board decides.
        hold(0);
        w.apply(
            "seat-on-held",
            "commander",
            json!({"operation":"seat_loop","enabled":true,"skip":[],"reason":"Turn it on","expected":0}),
        );
        until("a board-read reason", || {
            let reason = w.show()["seat"]["reason"].as_str()?.to_owned();
            reason.starts_with("ready_blocked: 1 ready").then_some(())
        });
        hold(1);
        // The skipped board read still authenticates main.
        let seat_key = w.directory.path().join("seat.key");
        std::fs::write(&seat_key, format!("{STARTER}:{}\n", "0".repeat(64))).unwrap();
        w.stop();
        w.start();
        until("a refused key", || {
            let reason = w.show()["seat"]["reason"].as_str()?.to_owned();
            reason.starts_with("authenticate main").then_some(())
        });
        std::fs::remove_file(&seat_key).unwrap();
        w.stop();
        w.start();
        let reason = until("an idle reason", || {
            let reason = w.show()["seat"]["reason"].as_str()?.to_owned();
            reason.starts_with("ready_held").then_some(reason)
        });
        assert!(
            reason.starts_with("ready_held: 1 ready (0 taken, 1 held, 0 without a conversation)"),
            "{reason}"
        );
        std::thread::sleep(std::time::Duration::from_secs(3));
        assert!(stand.posts(201).is_empty(), "a held task starts nothing");
        // Released, the task is a candidate again, so a later tick reads the board and starts it.
        for (i, thread) in threads.iter().enumerate() {
            w.apply(
                &format!("release-{i}"),
                "commander",
                json!({"operation":"hold","thread":thread,"seconds":0,"reason":"Gate passed"}),
            );
        }
        super::super::delivery::worker_helpers::worker_record(stand, TASK);
    });
}

#[test]
fn the_loop_starts_nothing_without_takeable_work_and_notes_it() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    std::fs::create_dir_all(root.join("bin")).unwrap();
    std::fs::write(root.join("bin/codex"), AGENT).unwrap();
    std::fs::set_permissions(root.join("bin/codex"), PermissionsExt::from_mode(0o755)).unwrap();
    std::fs::write(
        root.join("agents.json"),
        json!([{"agent":"codex","account":"codex:1a40d318853e04e906f7","enabled":true}])
            .to_string(),
    )
    .unwrap();
    std::fs::write(root.join("seat-enabled"), "").unwrap();
    std::fs::write(root.join("resume-enabled"), "").unwrap();
    let stand = Overlord::start(&w, vec![]);
    w.start();
    seat_loop::ready_task(&w);
    seat_loop::enable(&w);
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert!(
        stand.posts(201).is_empty(),
        "no window without takeable work"
    );
    let view = w.show();
    assert_eq!(view["seat"]["enabled"], true);
    w.stop();
}

/// The start runs in another process, so only what it leaves in the slot folder can end the
/// resume loop's rest.
#[test]
fn a_start_by_hand_under_an_automatic_name_is_registered_while_the_resume_loop_rests() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    let stand = Overlord::start(&w, vec![]);
    w.start();
    seat_loop::ready_task(&w);
    let cwd = root.join("slots/1");
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":77,"started":5,"cwd":cwd}),
    )]);
    // The setup's last write is looked at within one interval, and the loop then rests.
    std::thread::sleep(std::time::Duration::from_secs(6));
    let hash = <sha2::Sha256 as sha2::Digest>::digest(TASK.as_bytes());
    let hash: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    let name = format!("ar-{}-1", &hash[..16]);
    let started = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "start"])
        .arg(&w.store)
        .arg(&w.endpoint)
        .arg(w.credential(STARTER))
        .args([&name, TASK, "codex", "%1"])
        .env(
            "PATH",
            format!(
                "{}:{}",
                root.join("bin").display(),
                crate::serve::server_tools(&root).display()
            ),
        )
        .env("CODEX_HOME", root.join("codex-home"))
        .env("AC_WORKER_AGENTS", root.join("agents.json"))
        .env("AC_REPOSITORIES", root.join("repositories.json"))
        .env("AC_SLOTS", root.join("slots"))
        .env(
            "AC_OVERLORD",
            std::fs::read_to_string(root.join("overlord")).unwrap(),
        )
        .output()
        .unwrap();
    assert!(started.status.success(), "{started:?}");
    super::super::delivery::worker_helpers::worker_entry(&stand);
    std::fs::write(root.join("slots/1/tree/.worker/.ac/agent"), "123").unwrap();
    stand.set(vec![pane(
        "%5",
        "codex",
        "native-seat",
        "running",
        json!({"pid":123,"started":6,"cwd":cwd,"task":{"finished_at":null}}),
    )]);
    super::super::delivery::worker_helpers::registered(&w, &name);
    w.stop();
}
