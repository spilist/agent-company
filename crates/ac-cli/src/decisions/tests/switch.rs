use super::*;

fn now() -> String {
    OffsetDateTime::now_utc().format(&Rfc3339).unwrap()
}

fn pause() {
    thread::sleep(Duration::from_millis(30));
}

#[test]
fn a_vault_key_alone_does_not_turn_sending_on() {
    let (_home, home) = with_vault(A);
    let mock = Mock::start();
    let refused = || {
        assert!(sending_since_at(&home).is_none());
        let error = judge(&home, &mock.url, &json!("safe")).unwrap_err();
        assert!(error.to_string().contains("off"), "{error}");
    };
    std::fs::remove_file(home.join(SWITCH)).unwrap();
    refused();
    for word in ["", "off", "ON", "on off", "true"] {
        turn(&home, word);
        refused();
    }
    std::fs::remove_file(home.join(SWITCH)).unwrap();
    std::fs::write(home.join("elsewhere"), "on").unwrap();
    std::os::unix::fs::symlink(home.join("elsewhere"), home.join(SWITCH)).unwrap();
    refused();
    assert!(mock.seen().is_empty());
}

#[test]
fn text_written_while_sending_was_off_is_not_sent_after_it_is_turned_on() {
    let (_home, home) = with_vault(A);
    let mock = Mock::start();
    let send = |at: &str| predicate_at(&home, &mock.url, &json!("safe"), at, "p", "judge");
    turn(&home, "on");
    pause();
    let first = now();
    mock.push(Reply::Json(ok_body(0.5)));
    assert!(send(&first).is_ok());
    pause();
    turn(&home, "off");
    pause();
    let during = now();
    pause();
    turn(&home, "on\n");
    pause();
    for old in [first.as_str(), &during, "", "yesterday"] {
        assert!(send(old).is_err(), "{old}");
    }
    assert_eq!(mock.seen().len(), 1);
    mock.push(Reply::Json(ok_body(0.5)));
    assert!(send(&now()).is_ok());
}
