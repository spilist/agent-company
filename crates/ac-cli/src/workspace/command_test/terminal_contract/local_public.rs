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
