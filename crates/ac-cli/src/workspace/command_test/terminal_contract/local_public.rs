use super::*;

#[test]
fn local_public_route_must_answer_and_self_refusal_uses_loopback_for_config_checks() {
    let mut world = World::new();
    let board_address = format!("{}/", world.endpoint);
    let public = Fake::start(behavior("alpha", &board_address, BOARD_OVERLORD));
    {
        let mut state = public.state.lock().unwrap();
        state.behavior.local_refusal = true;
        state.behavior.peer_urls = vec![
            ("alpha".into(), "https://alpha.tail.test:7377".into()),
            ("main".into(), "https://main.tail.test:7377".into()),
            ("mac".into(), "https://mac.tail.test:7377".into()),
        ];
    }
    world.peer_map = vec![
        format!("alpha={}", public.base),
        format!("main={}", world.main.base),
        format!("mac={}", world.mac.base),
    ];
    World::assert_code(&world.check(), 0);
    world.local.state.lock().unwrap().behavior.login_allowed = false;
    let denied = world.check();
    World::assert_code(&denied, 1);
    let text = World::text(&denied);
    assert!(text.contains("alpha browser origin"), "{text}");
    assert!(text.contains("commander login"), "{text}");
    world.local.state.lock().unwrap().behavior.login_allowed = true;
    World::assert_code(&world.check(), 0);
    assert!(
        world
            .local
            .state
            .lock()
            .unwrap()
            .requests
            .iter()
            .any(|request| request.starts_with("GET /api/access?login="))
    );
    world.peer_map[0] = "alpha=http://127.0.0.1:9".into();
    let down = world.check();
    World::assert_code(&down, 2);
    let text = World::text(&down);
    assert!(text.contains("alpha browser origin"), "{text}");
}

#[test]
fn local_board_host_public_embed_roster_and_sessions_are_probed_and_recover() {
    let mut world = World::new();
    let board_address = format!("{}/", world.endpoint);
    let origin = world.board.base.clone();
    let public = Fake::start(behavior("main", &board_address, BOARD_OVERLORD));
    {
        let mut state = public.state.lock().unwrap();
        state.behavior.local_refusal = true;
        state.behavior.frame_ancestors = origin.clone();
        state.behavior.peer_urls = vec![
            ("alpha".into(), "https://alpha.tail.test:7377".into()),
            ("main".into(), "https://main.tail.test:7377".into()),
            ("mac".into(), "https://mac.tail.test:7377".into()),
        ];
    }
    let settings = fs::read_to_string(&world.settings).unwrap();
    let rewritten = settings
        .replace("MACHINE=alpha", "MACHINE=main")
        .replace(
            "AC_OVERLORD_PAGE=https://alpha.tail.test:7377",
            "AC_OVERLORD_PAGE=https://main.tail.test:7377",
        )
        .replace(&world.local.base, &world.main.base);
    fs::write(&world.settings, rewritten).unwrap();
    world.peer_map[1] = format!("main={}", public.base);
    World::assert_code(&world.check(), 0);
    let requests = public.state.lock().unwrap().requests.clone();
    for expected in [
        "GET /api/peers",
        "OPTIONS /api/sessions?read_only=1",
        "GET /api/sessions?read_only=1",
        "GET /embed/t/main/0",
    ] {
        assert!(
            requests.iter().any(|request| request == expected),
            "{expected}: {requests:?}"
        );
    }

    {
        let mut state = public.state.lock().unwrap();
        state.behavior.session_get_status = Some(404);
    }
    let session_refused = world.check();
    World::assert_code(&session_refused, 1);
    let text = World::text(&session_refused);
    assert!(
        text.contains("main browser origin and session list"),
        "{text}"
    );
    public.state.lock().unwrap().behavior.session_get_status = None;
    World::assert_code(&world.check(), 0);

    public.state.lock().unwrap().behavior.local_refusal = false;
    {
        let mut state = public.state.lock().unwrap();
        state.behavior.peer_urls = vec![
            ("alpha".into(), "https://alpha.tail.test:7377".into()),
            ("main".into(), "https://wrong.tail.test:7377".into()),
            ("mac".into(), "https://mac.tail.test:7377".into()),
        ];
    }
    let roster = world.check();
    World::assert_code(&roster, 1);
    let text = World::text(&roster);
    assert!(text.contains("main board Overlord peer roster"), "{text}");
    {
        let mut state = public.state.lock().unwrap();
        state.behavior.peer_urls = vec![
            ("alpha".into(), "https://alpha.tail.test:7377".into()),
            ("main".into(), "https://main.tail.test:7377".into()),
            ("mac".into(), "https://mac.tail.test:7377".into()),
        ];
    }
    World::assert_code(&world.check(), 0);

    public.state.lock().unwrap().behavior.embed_status = Some(404);
    let missing = world.check();
    World::assert_code(&missing, 1);
    let text = World::text(&missing);
    assert!(
        text.contains("main public terminal embed and frame policy"),
        "{text}"
    );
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
    let smoke = command.output().unwrap();
    World::assert_code(&smoke, 1);
    let smoke_text = World::text(&smoke);
    assert!(
        smoke_text.contains("main public terminal embed and frame policy"),
        "{smoke_text}"
    );
    assert!(
        public.state.lock().unwrap().posts.is_empty(),
        "smoke must not create or key after failed public embed check"
    );

    public.state.lock().unwrap().behavior.embed_status = None;
    public.state.lock().unwrap().behavior.frame_ancestors = "https://old.tail.test:7377".into();
    let frame = world.check();
    World::assert_code(&frame, 1);
    assert!(
        World::text(&frame).contains("frame-ancestors"),
        "{}",
        World::text(&frame)
    );
    public.state.lock().unwrap().behavior.frame_ancestors = origin.clone();
    World::assert_code(&world.check(), 0);

    public.state.lock().unwrap().behavior.session_get_status = Some(404);
    let sessions = world.check();
    World::assert_code(&sessions, 1);
    assert!(
        World::text(&sessions).contains("main browser origin and session list"),
        "{}",
        World::text(&sessions)
    );
    public.state.lock().unwrap().behavior.session_get_status = None;
    World::assert_code(&world.check(), 0);

    public.state.lock().unwrap().behavior.embed_status = Some(503);
    let unknown = world.check();
    World::assert_code(&unknown, 2);
    assert!(
        World::text(&unknown).contains("main public terminal embed and frame policy"),
        "{}",
        World::text(&unknown)
    );
    public.state.lock().unwrap().behavior.embed_status = None;
    World::assert_code(&world.check(), 0);
}
