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
    world.peer_map[0] = "alpha=http://127.0.0.1:9".into();
    let down = world.check();
    World::assert_code(&down, 2);
    let text = World::text(&down);
    assert!(text.contains("alpha browser origin"), "{text}");
}

#[test]
fn local_board_host_public_embed_is_probed_and_proxy_404_fails_closed() {
    let mut world = World::new();
    let board_address = format!("{}/", world.endpoint);
    let public = Fake::start(behavior("main", &board_address, BOARD_OVERLORD));
    {
        let mut state = public.state.lock().unwrap();
        state.behavior.local_refusal = true;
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
    assert!(
        requests
            .iter()
            .any(|request| request == "GET /embed/t/main/0"),
        "{requests:?}"
    );

    {
        let mut state = public.state.lock().unwrap();
        state.behavior.local_refusal = false;
        state.behavior.embed_status = Some(404);
    }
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
}
