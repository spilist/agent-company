use super::*;

#[test]
fn only_a_readable_open_switch_on_an_unloaded_machine_admits_an_unskipped_cli() {
    let on = |skip: &[&str]| Ok(Settings::skipping(skip));
    let named = || Ok("host-a".to_owned());
    let open = judge(on(&["claude@host-a", "codex@host-b"]), named, false);
    assert_eq!((open.admits("claude"), open.admits("codex")), (false, true));
    let unnamed = judge(on(&["claude@host-a"]), || Err("down".into()), false);
    assert!(matches!(unnamed.stop, Some(Stop::Unreadable(_))));
    for (admission, stop) in [
        (judge(Ok(Settings::default()), named, false), Stop::Off),
        (judge(on(&[]), named, true), Stop::Overloaded),
        (
            judge(Err("locked".into()), named, false),
            Stop::Unreadable("locked".into()),
        ),
    ] {
        assert!(!admission.admits("codex"));
        assert_eq!(admission.stop, Some(stop));
    }
}
