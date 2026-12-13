use super::{super::Workspace, OWN, pane, sql, started, until};
use serde_json::{Value, json};
use std::time::Duration;

fn poll(w: &Workspace, actor: &str, route: &str, tag: &str) -> (u16, String) {
    let key = std::fs::read_to_string(w.credential(actor)).unwrap();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let response = agent
        .get(format!("{}/api/{route}", w.endpoint))
        .header("authorization", format!("Bearer {}", key.trim()))
        .header("if-none-match", tag)
        .call()
        .unwrap();
    let tag = response.headers()["etag"].to_str().unwrap().to_owned();
    (response.status().as_u16(), tag)
}

fn state(w: &Workspace, tag: &str) -> (u16, String) {
    poll(w, "commander", "state", tag)
}

#[test]
fn push_route_changes_refresh_the_board_even_at_constant_registration_count() {
    let w = Workspace::new();
    let auth = format!(
        "Bearer {}",
        std::fs::read_to_string(w.credential("commander"))
            .unwrap()
            .trim()
    );
    let url = format!("{}/api/push/settings/test_device_123456", w.endpoint);
    let registered = || {
        ureq::get(&url)
            .header("authorization", &auth)
            .call()
            .unwrap()
            .body_mut()
            .read_json::<Value>()
            .unwrap()["registered"]
            .clone()
    };
    assert_eq!(registered(), false);
    let save = || {
        ureq::put(&url)
            .header("authorization", &auth)
            .send_json(json!({"registerOnly":true,"route":"off","decisions":true,"comments":false}))
    };
    save().unwrap();
    assert_eq!(registered(), true);
    assert!(matches!(save(), Err(ureq::Error::StatusCode(_))));
    let tag = state(&w, "none").1;
    assert_eq!(w.show()["push_decisions"], 0);
    let devices = rusqlite::Connection::open(w.store.join("push-devices.sqlite3")).unwrap();
    devices
        .execute(
            "UPDATE devices SET route='overlord',endpoint='https://push.example.test/phone'",
            [],
        )
        .unwrap();
    assert_eq!(state(&w, &tag).0, 200);
    let view = w.show();
    assert_eq!(view["push_devices"], 1);
    assert_eq!(view["push_decisions"], 1);
    assert!(!view.to_string().contains("push.example.test"));
}

#[test]
fn upgrade_attention_refreshes_the_board_without_a_database_write() {
    let w = Workspace::new();
    let tag = state(&w, "none").1;
    let runtime = w.store.join("runtime");
    std::fs::create_dir_all(&runtime).unwrap();
    let marker = runtime.join("upgrade-pending");
    std::fs::write(&marker, "incomplete").unwrap();
    let (status, pending) = state(&w, &tag);
    assert_eq!(status, 200);
    let look = std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "look", &w.endpoint])
        .arg(w.credential("commander"))
        .output()
        .unwrap();
    assert!(look.status.success());
    let board = String::from_utf8(look.stdout).unwrap();
    assert!(board.contains("Workspace upgrade"), "{board}");
    std::fs::remove_file(marker).unwrap();
    assert_eq!(state(&w, &pending).0, 200);
}

fn counter(w: &Workspace) -> Vec<u8> {
    std::fs::read(w.store.join("journal.sqlite3")).unwrap()[24..28].to_vec()
}

#[cfg(target_os = "linux")]
fn read(w: &Workspace) -> u64 {
    let io = format!("/proc/{}/io", w.server.as_ref().unwrap().id());
    let text = std::fs::read_to_string(io).unwrap();
    let bytes = text.lines().find_map(|line| line.strip_prefix("rchar: "));
    bytes.unwrap().parse().unwrap()
}

fn observe(w: &Workspace, key: &str, level: &str, seconds: [u64; 3]) {
    let [valid, unknown, settle] = seconds;
    w.apply(key, "worker-a", json!({"operation":"observe","valid_seconds":valid,"unknown_seconds":unknown,"settle_seconds":settle,"readings":[{"subject":"build","level":level,"summary":""}]}));
}

fn occurrences(w: &Workspace, filter: &str) -> i64 {
    // A busy timeout, as in production opens: the server ticks while this test
    // polls, so without it the open races the server's writes (disk I/O error).
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.busy_timeout(Duration::from_secs(5)).unwrap();
    let count = format!("SELECT COUNT(*) FROM workspace_occurrences WHERE {filter}");
    db.query_row(&count, [], |row| row.get(0)).unwrap()
}

#[test]
fn an_unchanged_state_answers_not_modified_and_a_comment_a_reading_or_its_silence_changes_the_tag()
{
    let w = Workspace::new();
    let mut tag = state(&w, "none").1;
    assert_eq!(state(&w, &tag), (304, tag.clone()));
    for (actor, command) in [
        (
            "commander",
            json!({"operation":"discuss","target":{"kind":"main"},"body":"A comment"}),
        ),
        (
            "worker-a",
            json!({"operation":"observe","valid_seconds":1,"readings":[{"subject":"build","level":"ok","summary":""}]}),
        ),
    ] {
        w.apply(&format!("tag-{actor}"), actor, command);
        let (status, changed) = state(&w, &tag);
        assert_eq!(status, 200);
        assert_ne!(changed, tag);
        assert_eq!(state(&w, &changed), (304, changed.clone()));
        tag = changed;
    }
    until("the quiet reading turns unknown", || {
        (state(&w, &tag).0 == 200).then_some(())
    });
    let stale = w.show()["conditions"][0]["stale"].clone();
    assert_eq!(stale, true);
}

#[test]
fn a_tag_answers_only_its_own_reader_and_selection() {
    let w = Workspace::new();
    let tag = state(&w, "none").1;
    for (actor, route) in [
        ("worker-a", "state"),
        ("commander", "state?session=worker-a"),
    ] {
        let (status, other) = poll(&w, actor, route, &tag);
        assert_eq!(status, 200, "{actor} {route}");
        assert_ne!(other, tag);
    }
    assert_eq!(state(&w, &tag).0, 304);
}

#[test]
fn an_occurrence_leaving_the_count_and_an_edited_published_file_change_the_tag_without_a_write() {
    let w = Workspace::new();
    w.accepted();
    w.apply("proposal", "worker-a", w.proposal("Recovery result", None));
    w.apply("publication", "commander", w.publish("proposal"));
    sql(
        &w,
        "INSERT INTO workspace_occurrences(kind,source,subject,cause,began_at,ended_at) VALUES ('condition','worker-a','gone','attention',strftime('%Y-%m-%dT%H:%M:%fZ','now','-7 days','+5 seconds'),'2000-01-01T00:00:00.000Z')",
    );
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(w.show()["occurrences"]["began"], 1);
    let (tag, stored) = (state(&w, "none").1, counter(&w));
    let tag = until("the occurrence leaves the count", || {
        Some(state(&w, &tag)).filter(|(status, _)| *status == 200)
    })
    .1;
    until("the count to agree", || {
        (w.show()["occurrences"]["began"] == json!(0)).then_some(())
    });
    assert_eq!(state(&w, &tag).0, 304);
    let path = w.show()["wiki"]["publications"][0]["path"].clone();
    let path = w.store.join(path.as_str().unwrap());
    let mut edited = std::fs::read(&path).unwrap();
    edited.push(b'\n');
    std::fs::write(&path, edited).unwrap();
    assert_eq!(state(&w, &tag).0, 200);
    assert_eq!(
        w.show()["wiki"]["publications"][0]["observation"],
        "different"
    );
    assert_eq!(counter(&w), stored);
}

#[cfg(target_os = "linux")]
#[test]
fn a_store_in_write_ahead_mode_is_never_answered_not_modified_and_never_skipped() {
    let mut w = Workspace::new();
    w.stop();
    sql(&w, "PRAGMA journal_mode=WAL");
    w.start();
    let tag = state(&w, "none").1;
    assert_eq!(state(&w, &tag).0, 200);
    let before = read(&w);
    until("the store to be written", || {
        (read(&w) - before > 4096).then_some(())
    });
}

#[cfg(target_os = "linux")]
#[test]
fn an_idle_controller_reads_only_the_store_header_until_the_store_changes() {
    let w = Workspace::new();
    // A stable change counter alone does not mean the controller is idle:
    // after a write (here, registering the fixture workers) each background
    // loop runs one maintenance pass that legitimately reads whole pages,
    // and those passes can land seconds after the write because their
    // cadences reach 5s. Wait out a full longest cadence with no counter
    // change, so every such pass has run and the loops have skipped back to
    // header checks, then measure a short window.
    let mut stable = counter(&w);
    let mut since = std::time::Instant::now();
    until("the store to stay unchanged for a full pass cycle", || {
        let now_counter = counter(&w);
        if now_counter != stable {
            stable = now_counter;
            since = std::time::Instant::now();
            return None;
        }
        (since.elapsed() >= Duration::from_secs(7)).then_some(())
    });
    let before = read(&w);
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(counter(&w), stable);
    let idle = read(&w) - before;
    // Seven header-checking loops run on 1-5s cadences, each reading 28 bytes
    // per check; a 2s window holds at most two checks per loop. The bound
    // below allows scheduler jitter on top, and stays far below any
    // whole-file read.
    assert!(idle <= 28 * 12, "{idle} bytes read while idle");
}

#[test]
fn an_idle_controller_still_begins_an_occurrence_when_unknown_has_lasted() {
    let w = Workspace::new();
    observe(&w, "unknown", "unknown", [600, 4, 300]);
    let stored = counter(&w);
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(occurrences(&w, "1"), 0);
    until("the lasting unknown begins an occurrence", || {
        (occurrences(&w, "cause='unknown' AND kind='condition'") == 1).then_some(())
    });
    assert_ne!(counter(&w), stored);
}

#[test]
fn an_idle_controller_still_ends_an_outage_when_its_reporter_has_been_back_for_the_settle_time() {
    let w = Workspace::new();
    observe(&w, "quiet", "ok", [1, 1, 5]);
    until("the outage begins", || {
        (occurrences(&w, "kind='outage' AND ended_at IS NULL") == 1).then_some(())
    });
    std::thread::sleep(Duration::from_secs(5));
    observe(&w, "back", "ok", [600, 1, 5]);
    std::thread::sleep(Duration::from_millis(3500));
    assert_eq!(occurrences(&w, "kind='outage' AND ended_at IS NULL"), 1);
    until("the outage ends", || {
        (occurrences(&w, "kind='outage' AND ended_at IS NOT NULL") == 1).then_some(())
    });
}

#[test]
fn an_idle_controller_still_sees_a_reading_dated_ahead_once_its_time_arrives() {
    let w = Workspace::new();
    observe(&w, "ahead", "ok", [600, 900, 300]);
    sql(
        &w,
        "UPDATE workspace_readings SET level='attention',observed_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','+6 seconds'),since=strftime('%Y-%m-%dT%H:%M:%fZ','now','+6 seconds')",
    );
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(occurrences(&w, "1"), 0);
    until("the reading's time arrives", || {
        (occurrences(&w, "cause='attention'") == 1).then_some(())
    });
}

#[test]
fn a_conversation_shows_the_one_certain_pane_of_its_receiver_and_the_state_tag_follows_it() {
    let own = |id: &str, more: Value| pane(id, "codex", OWN, "working", more);
    let stranger = pane("%7", "codex", &format!("{OWN}b"), "idle", json!({}));
    let with = |own: Vec<Value>| [vec![stranger.clone()], own].concat();
    let (w, stand, thread) = started(with(vec![]));
    sql(
        &w,
        "INSERT INTO workspace_acknowledgements SELECT 'worker-a',id,recorded_at,0 FROM workspace_comments",
    );
    let shown = || w.show()["panes"].clone();
    let one = json!({thread: {"host":"fixture","pane":"%1"}});
    let mut tag = until("the input to stop waiting", || {
        let (_, tag) = state(&w, "");
        (shown() == Value::Null && state(&w, &tag).0 == 304).then_some(tag)
    });
    for (panes, expected) in [
        (vec![own("%1", json!({}))], &one),
        (
            vec![own("%1", json!({})), own("%2", json!({}))],
            &Value::Null,
        ),
        (vec![own("%1", json!({}))], &one),
        (vec![own("%1", json!({"state_approx":true}))], &Value::Null),
        (vec![own("%1", json!({}))], &one),
    ] {
        stand.set(with(panes));
        until("the state to follow the panes", || {
            (shown() == *expected).then_some(())
        });
        let (status, next) = state(&w, &tag);
        assert_eq!(status, 200);
        assert_ne!(next, tag);
        assert_eq!(state(&w, &next).0, 304);
        tag = next;
    }
    let idle = |id: &str, session: &str| pane(id, "codex", session, "idle", json!({}));
    stand.set(vec![idle("%7", "thread-b"), idle("%1", OWN)]);
    stand.rounds();
    assert_eq!(state(&w, &tag).0, 304);
    assert_eq!(w.show()["overlord"], "https://overlord.test");
    std::thread::sleep(Duration::from_secs(13));
    assert_eq!(shown(), Value::Null);
    until("the pane to return", || (shown() == one).then_some(()));
    for page in [
        "https://overlord.test/",
        "https://overlord.test/x",
        "javascript:x",
    ] {
        let origin = w.endpoint.trim_end_matches("/agent-company");
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "serve"])
            .arg(&w.store)
            .arg(w.directory.path().join("assets"))
            .arg(origin.trim_start_matches("http://"))
            .arg(origin)
            .env("AC_OVERLORD_PAGE", page)
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&output.stderr).contains("AC_OVERLORD_PAGE must be"));
    }
}
