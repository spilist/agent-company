use super::super::*;
use serde_json::json;
use std::{fs, process::Output};

#[path = "terminal_contract/fake.rs"]
mod fake;
use fake::{Behavior, Fake};
#[path = "terminal_contract/local_public.rs"]
mod local_public;
#[path = "terminal_contract/smoke_exit.rs"]
mod smoke_exit;

const BOARD_OVERLORD: &str = "https://main.tail.test:7377";

struct World {
    _directory: tempfile::TempDir,
    settings: std::path::PathBuf,
    overlord: std::path::PathBuf,
    endpoint: String,
    board: Fake,
    local: Fake,
    main: Fake,
    mac: Fake,
    peer_map: Vec<String>,
}

fn behavior(host: &str, board: &str, origin: &str) -> Behavior {
    Behavior::new(host, board, origin)
}

impl World {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let endpoint_placeholder = "http://127.0.0.1:0/agent-company".to_owned();
        let board = Fake::start(behavior("board", &endpoint_placeholder, ""));
        let endpoint = format!("{}/agent-company", board.base);
        let board_address = format!("{endpoint}/");
        let origin = board.base.clone();
        let local = Fake::start(behavior("alpha", &board_address, BOARD_OVERLORD));
        let main = Fake::start(behavior("main", &board_address, BOARD_OVERLORD));
        let mac = Fake::start(behavior("mac", &board_address, BOARD_OVERLORD));
        let peers = vec![
            (
                "alpha".to_owned(),
                "https://alpha.tail.test:7377".to_owned(),
            ),
            ("main".to_owned(), "https://main.tail.test:7377".to_owned()),
            ("mac".to_owned(), "https://mac.tail.test:7377".to_owned()),
        ];
        for fake in [&local, &main, &mac] {
            let mut state = fake.state.lock().unwrap();
            state.behavior.peer_urls = peers.clone();
            state.behavior.frame_ancestors = origin.clone();
        }
        {
            let mut state = board.state.lock().unwrap();
            state.behavior.frame_target = BOARD_OVERLORD.to_owned();
        }
        let settings = directory.path().join("workspace.env");
        let overlord = directory.path().join("hosts.env");
        let peer_map = vec![
            format!("alpha={}", local.base),
            format!("main={}", main.base),
            format!("mac={}", mac.base),
        ];
        let world = Self {
            _directory: directory,
            settings,
            overlord,
            endpoint,
            board,
            local,
            main,
            mac,
            peer_map,
        };
        world.write_settings();
        world.write_overlord();
        world
    }

    fn write_settings(&self) {
        fs::write(
            &self.settings,
            format!(
                "MACHINE=alpha\nTAILNET=tail.test\nMAIN=main\nCOMMANDER_LOGIN=a@x\nSTORE=/store\nASSETS=/assets\nBIND=127.0.0.1:4817\nOVERLORD={}\nOVERLORD_PORT=7377\nAC_OVERLORD_PAGE=https://alpha.tail.test:7377\nAC_BOARD_OVERLORD_PAGE={BOARD_OVERLORD}\nAC_TERMINAL_HOSTS=alpha main mac\nAC_OVERLORD={}\nENDPOINT={}\n",
                self.local.base, self.local.base, self.endpoint
            ),
        )
        .unwrap();
    }

    fn write_overlord(&self) {
        fs::write(
            &self.overlord,
            format!(
                "OVERLORD_BOARD={}/\nOVERLORD_HOSTS='alpha main mac'\nOVERLORD_PORT='7377'\nOVERLORD_BOARD_OVERLORD_ORIGIN={BOARD_OVERLORD}\n",
                self.endpoint
            ),
        )
        .unwrap();
    }

    fn check(&self) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
        command
            .args(["workspace", "terminal-check", &self.endpoint])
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

    fn text(output: &Output) -> String {
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    }

    fn assert_code(output: &Output, code: i32) {
        assert_eq!(output.status.code(), Some(code), "{}", World::text(output));
    }

    fn operational_requests(&self) -> Vec<String> {
        [&self.board, &self.local, &self.main, &self.mac]
            .into_iter()
            .flat_map(|fake| fake.state.lock().unwrap().requests.clone())
            .collect()
    }
}

#[test]
fn config_file_errors_keep_local_paths_out_of_output() {
    let world = World::new();
    let missing = world._directory.path().join("private-name/workspace.env");
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "terminal-check", &world.endpoint])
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
        .args(["workspace", "terminal-check", &world.endpoint])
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

#[test]
fn the_current_endpoint_not_a_healthy_old_board_is_the_authority() {
    let world = World::new();
    World::assert_code(&world.check(), 0);
    let old = world.endpoint.clone();
    let new = "http://127.0.0.1:9/agent-company";
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command
        .args(["workspace", "terminal-check", new])
        .arg("--settings")
        .arg(&world.settings)
        .arg("--overlord-config")
        .arg(&world.overlord)
        .arg("--allow-http");
    for mapping in &world.peer_map {
        command.arg("--peer-map").arg(mapping);
    }
    let moved = command.output().unwrap();
    World::assert_code(&moved, 1);
    let text = World::text(&moved);
    assert!(text.contains("current ENDPOINT"), "{text}");
    assert!(!text.contains(&old), "{text}");
}

#[test]
fn missing_keys_rosters_and_every_http_stage_fail_closed_and_recover() {
    let world = World::new();
    World::assert_code(&world.check(), 0);
    for request in world.operational_requests() {
        assert!(
            request.starts_with("GET ") || request.starts_with("OPTIONS "),
            "{request}"
        );
        assert!(!request.contains("/api/keys"), "{request}");
        assert!(!request.contains("/api/terminal-create"), "{request}");
        assert!(!request.contains("terminal-open"), "{request}");
        if request.contains("/api/sessions") {
            assert!(request.contains("read_only=1"), "{request}");
        }
    }

    let settings = fs::read_to_string(&world.settings).unwrap();
    fs::write(
        &world.settings,
        settings.replace("AC_TERMINAL_HOSTS=alpha main mac\n", ""),
    )
    .unwrap();
    let missing = world.check();
    World::assert_code(&missing, 1);
    assert!(World::text(&missing).contains("AC_TERMINAL_HOSTS"));
    fs::write(&world.settings, settings).unwrap();

    let overlord = fs::read_to_string(&world.overlord).unwrap();
    fs::write(
        &world.overlord,
        overlord.replace("OVERLORD_HOSTS='alpha main mac'", "OVERLORD_HOSTS='alpha'"),
    )
    .unwrap();
    let local_only = world.check();
    World::assert_code(&local_only, 1);
    assert!(World::text(&local_only).contains("OVERLORD_HOSTS"));
    fs::write(&world.overlord, overlord).unwrap();

    let overlord = fs::read_to_string(&world.overlord).unwrap();
    fs::write(
        &world.overlord,
        overlord
            .lines()
            .filter(|line| !line.starts_with("OVERLORD_BOARD="))
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .unwrap();
    let board = world.check();
    World::assert_code(&board, 1);
    assert!(World::text(&board).contains("OVERLORD_BOARD"));
    fs::write(&world.overlord, overlord).unwrap();

    world.board.state.lock().unwrap().behavior.frame_target = "https://old.tail.test:7377".into();
    let frame = world.check();
    World::assert_code(&frame, 1);
    assert!(World::text(&frame).contains("board frame policy"));
    world.board.state.lock().unwrap().behavior.frame_target = BOARD_OVERLORD.into();

    world.main.state.lock().unwrap().behavior.peer_urls.pop();
    let roster = world.check();
    World::assert_code(&roster, 1);
    assert!(World::text(&roster).contains("board Overlord peer roster"));
    world
        .main
        .state
        .lock()
        .unwrap()
        .behavior
        .peer_urls
        .push(("mac".into(), "https://mac.tail.test:7377".to_owned()));

    world.mac.state.lock().unwrap().behavior.peer_urls.pop();
    let remote_roster = world.check();
    World::assert_code(&remote_roster, 1);
    assert!(
        World::text(&remote_roster).contains("mac peer roster"),
        "{}",
        World::text(&remote_roster)
    );
    world
        .mac
        .state
        .lock()
        .unwrap()
        .behavior
        .peer_urls
        .push(("mac".into(), "https://mac.tail.test:7377".to_owned()));

    world.mac.state.lock().unwrap().behavior.board = "https://old.tail.test/agent-company/".into();
    let remote_board = world.check();
    World::assert_code(&remote_board, 1);
    assert!(
        World::text(&remote_board).contains("mac peer roster"),
        "{}",
        World::text(&remote_board)
    );
    let board_address = format!("{}/", world.endpoint);
    world.mac.state.lock().unwrap().behavior.board = board_address;

    world.mac.state.lock().unwrap().behavior.cors_origin = "https://old.tail.test:7377".into();
    let cors = world.check();
    World::assert_code(&cors, 1);
    let text = World::text(&cors);
    assert!(text.contains("mac browser origin"), "{text}");
    world.mac.state.lock().unwrap().behavior.cors_origin = BOARD_OVERLORD.into();

    world.mac.state.lock().unwrap().behavior.status = Some(503);
    let unknown = world.check();
    World::assert_code(&unknown, 2);
    let text = World::text(&unknown);
    assert!(text.contains("mac browser origin"), "{text}");
    world.mac.state.lock().unwrap().behavior.status = None;

    World::assert_code(&world.check(), 0);
}

#[test]
fn terminal_smoke_uses_only_its_own_real_window_path() {
    let world = World::new();
    for fake in [&world.local, &world.main, &world.mac] {
        let mut state = fake.state.lock().unwrap();
        state.behavior.smoke = true;
    }
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command
        .args(["workspace", "terminal-smoke", &world.endpoint])
        .arg("--settings")
        .arg(&world.settings)
        .arg("--overlord-config")
        .arg(&world.overlord)
        .arg("--allow-http");
    for mapping in &world.peer_map {
        command.arg("--peer-map").arg(mapping);
    }
    let output = command.output().unwrap();
    World::assert_code(&output, 0);
    assert!(World::text(&output).contains("real terminal smoke passed"));
    let local = world.local.state.lock().unwrap();
    assert!(local.posts.iter().any(|post| {
        post["text"]
            .as_str()
            .is_some_and(|text| text.starts_with("printf 'ac-smoke-"))
    }));
    assert!(
        local
            .writes
            .iter()
            .any(|(path, text)| path.ends_with("arrived") && text.starts_with("ac-key-arrived-"))
    );
    assert!(
        local
            .posts
            .iter()
            .any(|post| post["text"].as_str() == Some("exit"))
    );
}

#[test]
fn smoke_does_not_key_a_pane_whose_temporary_window_cannot_be_proved() {
    let world = World::new();
    for fake in [&world.local, &world.main, &world.mac] {
        let mut state = fake.state.lock().unwrap();
        state.behavior.smoke = true;
        state.behavior.smoke_unverified = true;
    }
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command
        .args(["workspace", "terminal-smoke", &world.endpoint])
        .arg("--settings")
        .arg(&world.settings)
        .arg("--overlord-config")
        .arg(&world.overlord)
        .arg("--allow-http");
    for mapping in &world.peer_map {
        command.arg("--peer-map").arg(mapping);
    }
    let output = command.output().unwrap();
    World::assert_code(&output, 2);
    let local = world.local.state.lock().unwrap();
    assert_eq!(local.posts.len(), 1, "{:?}", local.posts);
    assert!(local.posts[0].get("request_id").is_some());
}

#[test]
fn an_unreachable_local_daemon_is_unknown_not_a_configuration_pass() {
    let world = World::new();
    let settings = fs::read_to_string(&world.settings).unwrap();
    fs::write(
        &world.settings,
        settings.replace(&world.local.base, "http://127.0.0.1:9"),
    )
    .unwrap();
    let output = world.check();
    World::assert_code(&output, 2);
    let text = World::text(&output);
    assert!(text.contains("alpha local session list"), "{text}");
    fs::write(&world.settings, settings).unwrap();
    World::assert_code(&world.check(), 0);
}

#[test]
fn watch_keeps_the_failed_host_stage_and_clears_after_recovery() {
    let world = World::new();
    let w = Workspace::new();
    let mut command = vec![
        env!("CARGO_BIN_EXE_ac").to_owned(),
        "workspace".into(),
        "terminal-check".into(),
        world.endpoint.clone(),
        "--settings".into(),
        world.settings.display().to_string(),
        "--overlord-config".into(),
        world.overlord.display().to_string(),
        "--allow-http".into(),
    ];
    for mapping in &world.peer_map {
        command.push("--peer-map".into());
        command.push(mapping.clone());
    }
    let checks = w.directory.path().join("terminal-checks.json");
    fs::write(
        &checks,
        json!({
            "every_seconds": 1,
            "valid_seconds": 22,
            "unknown_seconds": 1,
            "settle_seconds": 0,
            "checks": [{
                "subject": "terminal route",
                "owner": "worker-a",
                "notify_main_if_unowned": true,
                "command": command,
            }],
        })
        .to_string(),
    )
    .unwrap();
    let watch = || {
        let output = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "watch"])
            .arg(&w.endpoint)
            .arg(w.credential("worker-a"))
            .arg(&checks)
            .arg("--once")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let view = w.show();
        view["conditions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|condition| condition["subject"] == "terminal route")
            .cloned()
            .unwrap()
    };

    assert_eq!(watch()["level"], "ok");

    world.mac.state.lock().unwrap().behavior.cors_origin = "https://old.tail.test:7377".into();
    let attention = watch();
    assert_eq!(attention["level"], "attention");
    assert!(
        attention["summary"]
            .as_str()
            .unwrap()
            .contains("mac browser origin")
    );
    assert!(attention["occurrence"].is_object());

    world.mac.state.lock().unwrap().behavior.status = Some(503);
    let unknown = watch();
    assert_eq!(unknown["level"], "unknown");
    assert!(
        unknown["summary"]
            .as_str()
            .unwrap()
            .contains("mac browser origin")
    );

    world.mac.state.lock().unwrap().behavior.status = None;
    world.mac.state.lock().unwrap().behavior.cors_origin = BOARD_OVERLORD.into();
    let recovered = watch();
    assert_eq!(recovered["level"], "ok");
    assert!(recovered["occurrence"].is_null());
}
