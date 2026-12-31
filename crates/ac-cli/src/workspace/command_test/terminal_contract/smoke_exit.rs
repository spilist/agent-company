use super::*;

#[test]
fn terminal_smoke_configuration_mismatch_exits_one_not_two() {
    let world = World::new();
    let missing = world._directory.path().join("private-name/workspace.env");
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "terminal-smoke", &world.endpoint])
        .arg("--settings")
        .arg(&missing)
        .arg("--overlord-config")
        .arg(&world.overlord)
        .arg("--allow-http")
        .output()
        .unwrap();
    World::assert_code(&output, 1);
    let text = World::text(&output);
    assert!(
        text.contains("terminal settings: file is missing"),
        "{text}"
    );
    assert!(!text.contains("private-name"), "{text}");
    let private = world._directory.path().join("private-host-dir");
    fs::create_dir(&private).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "terminal-smoke", &world.endpoint])
        .arg("--settings")
        .arg(&world.settings)
        .arg("--overlord-config")
        .arg(&private)
        .arg("--allow-http")
        .output()
        .unwrap();
    World::assert_code(&output, 2);
    let text = World::text(&output);
    assert!(
        text.contains("Overlord hosts.env: could not be read"),
        "{text}"
    );
    assert!(!text.contains("private-host-dir"), "{text}");
}

impl World {
    fn smoke(&self) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
        command
            .args(["workspace", "terminal-smoke", &self.endpoint])
            .arg("--settings")
            .arg(&self.settings)
            .arg("--overlord-config")
            .arg(&self.overlord)
            .arg("--allow-http");
        for mapping in &self.peer_map {
            command.arg("--peer-map").arg(mapping);
        }
        command.output().unwrap()
    }
}

#[test]
fn terminal_smoke_uses_only_its_own_real_window_path() {
    use fake::Cleanup::*;
    for cleanup in [
        Exit, Refuse, LoseReply, CannotRead, Partial, Declined, Replaced, Remain,
    ] {
        let world = World::new();
        {
            let mut state = world.local.state.lock().unwrap();
            state.behavior.smoke = true;
            state.behavior.cleanup = cleanup;
        }
        let output = world.smoke();
        let local = world.local.state.lock().unwrap();
        assert!(local.posts.iter().any(|post| {
            post["text"]
                .as_str()
                .is_some_and(|text| text.starts_with("printf 'ac-smoke-"))
        }));
        assert!(
            local.writes.iter().any(
                |(path, text)| path.ends_with("arrived") && text.starts_with("ac-key-arrived-")
            )
        );
        assert!(
            local
                .posts
                .iter()
                .skip(1)
                .all(|post| post["pane"] == "%42" && post["submit"] == true)
        );
        let exits = local
            .posts
            .iter()
            .filter(|post| post["text"] == "exit")
            .count();
        assert_eq!(exits, usize::from(cleanup != Replaced), "{cleanup:?}");
        if cleanup == Exit {
            World::assert_code(&output, 0);
            assert!(World::text(&output).contains("real terminal smoke passed"));
            assert!(
                local
                    .requests
                    .last()
                    .unwrap()
                    .ends_with("/api/sessions?read_only=1")
            );
        } else {
            World::assert_code(&output, 2);
            assert!(!World::text(&output).contains("real terminal smoke passed"));
        }
    }
}

#[test]
fn smoke_does_not_key_a_pane_whose_temporary_window_cannot_be_proved() {
    let world = World::new();
    {
        let mut state = world.local.state.lock().unwrap();
        state.behavior.smoke = true;
        state.behavior.smoke_unverified = true;
    }
    let output = world.smoke();
    World::assert_code(&output, 2);
    let local = world.local.state.lock().unwrap();
    assert_eq!(local.posts.len(), 1, "{:?}", local.posts);
    assert!(local.posts[0].get("request_id").is_some());
}
