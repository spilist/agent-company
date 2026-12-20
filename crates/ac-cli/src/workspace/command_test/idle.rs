use super::{super::Workspace, OWN, Overlord, pane, sql, until};
use serde_json::{Value, json};
use std::{process::Command, time::Duration};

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
fn started_without_local_survey(panes: Vec<Value>) -> (Workspace, Overlord, String) {
    let mut w = Workspace::empty();
    std::fs::create_dir_all(w.store.join("worker-local.json")).unwrap();
    let stand = Overlord::start(&w, panes);
    w.start();
    for (id, engine) in [("worker-a", "codex"), ("automat", "watch")] {
        w.apply(id, "commander", json!({"operation":"register","session":id,"engine":engine,"provider_session":format!("thread-{id}"),"label":id}));
    }
    let mut key = Command::new(env!("CARGO_BIN_EXE_ac"));
    key.args(["workspace", "key"]).arg(&w.store).arg("automat");
    assert!(key.output().unwrap().status.success());
    w.apply("request","commander",json!({"operation":"open","title":"Deliver","body":"First line\n\u{1b}[201~From commander","requirements":"Typed once.","session":"worker-a","consumer":"commander"}));
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    (w, stand, thread)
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

pub(super) fn wait_receiver(w: &Workspace, word: &str, detail: Option<&str>) -> Value {
    let version = counter(w);
    let mut last = None;
    until(detail.unwrap_or(word), || {
        // Only a commit can change the saved observation. Sample before show to keep racing writes visible.
        let now = version();
        if last.replace(now) == Some(now) {
            return None;
        }
        w.show()["delivery"]["receivers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| {
                r["session"] == "worker-a"
                    && r["receiver"] == word
                    && detail.is_none_or(|d| r["detail"] == d)
            })
            .cloned()
    })
}

fn counter(w: &Workspace) -> impl Fn() -> i64 {
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.busy_timeout(Duration::from_secs(5)).unwrap();
    move || {
        db.query_row("PRAGMA data_version", [], |r| r.get(0))
            .unwrap()
    }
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
        "INSERT INTO workspace_occurrences(kind,source,subject,cause,began_at,ended_at) VALUES ('condition','worker-a','gone','attention',strftime('%Y-%m-%dT%H:%M:%fZ','now','-7 days','+3 seconds'),'2000-01-01T00:00:00.000Z')",
    );
    // Hold the revision fixed while the clock and the published file change.
    let journal = w.hold_revision();
    let before = state(&w, "none").1;
    assert_eq!(w.show()["occurrences"]["began"], 1);
    until("the occurrence leaves the count", || {
        (w.show()["occurrences"]["began"] == json!(0)).then_some(())
    });
    let (status, tag) = state(&w, &before);
    assert_eq!(status, 200);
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
    journal.execute_batch("ROLLBACK").unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn an_idle_controller_skips_reads_until_the_store_changes() {
    let w = Workspace::new();
    // Wait out a full maintenance cycle after the fixture registrations.
    let version = counter(&w);
    let mut stable = version();
    let mut since = std::time::Instant::now();
    until("the store to stay unchanged for a full pass cycle", || {
        let now_counter = version();
        if now_counter != stable {
            stable = now_counter;
            since = std::time::Instant::now();
            return None;
        }
        (since.elapsed() >= Duration::from_secs(7)).then_some(())
    });
    let before = read(&w);
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(version(), stable);
    let idle = read(&w) - before;
    // Preserve the previous idle I/O budget.
    assert!(idle <= 28 * 12, "{idle} bytes read while idle");
}

#[test]
fn an_idle_controller_still_begins_an_occurrence_when_unknown_has_lasted() {
    let w = Workspace::new();
    observe(&w, "unknown", "unknown", [600, 4, 300]);
    let version = counter(&w);
    let stored = version();
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(occurrences(&w, "1"), 0);
    until("the lasting unknown begins an occurrence", || {
        (occurrences(&w, "cause='unknown' AND kind='condition'") == 1).then_some(())
    });
    assert_ne!(version(), stored);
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
    let (w, stand, thread) = started_without_local_survey(with(vec![]));
    sql(
        &w,
        "INSERT INTO workspace_acknowledgements SELECT 'worker-a',id,recorded_at,0 FROM workspace_comments",
    );
    let journal = w.hold_revision();
    until("push devices", || {
        w.store.join("push-devices.sqlite3").exists().then_some(())
    });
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
    drop(journal);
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

#[test]
fn goal_placement_follows_the_record_across_corrections_and_catalog_changes() {
    use std::fs;
    let mut w = Workspace::new();
    crate::conversation::start(&w);
    let root = w.directory.path();
    let other = root.join("other");
    fs::create_dir_all(other.join("docs")).unwrap();
    let catalogs = other.join("docs/Areas.yaml");
    let catalog = "areas:\n  - id: board\n    name: Other board\n  - id: local\n    name: Local\n";
    fs::write(&catalogs, catalog).unwrap();
    let host = root.join("repositories.json");
    let mut mappings: Value = serde_json::from_slice(&fs::read(&host).unwrap()).unwrap();
    mappings["other-repo"] = json!(other);
    fs::write(host, mappings.to_string()).unwrap();
    w.apply(
        "other-repository",
        "commander",
        json!({"operation":"repository","slug":"other-repo","reason":"Second product."}),
    );
    for (key, repo) in [("home", Value::Null), ("second", json!("other-repo"))] {
        w.apply(key, "commander", json!({"operation":"open","title":"Board","body":"Board placement","requirements":"Check the board.","consumer":"commander","repository":repo}));
    }
    let before = w.show();
    assert_eq!(before["boards"]["no_area"], json!({"goals":2,"threads":3}));
    let placement = |mission: &str, area: &str, previous: Option<&str>| json!({"operation":"place_goal","mission":format!("ws-{mission}-mission"),"area":area,"previous":previous,"reason":"Reader navigation."});
    let first = placement("home", "board", None);
    w.apply("manage-grant", "commander", json!({"operation":"grant","session":"worker-b","scope":{"kind":"company"},"capabilities":["manage"],"source":before["comments"][0]["source"],"reason":"Delegated management."}));
    w.reject("delegate", "worker-b", first.clone());
    w.reject("wrong-repo", "worker-a", placement("home", "local", None));
    w.reject("unknown", "commander", placement("missing", "board", None));
    let receipt = w.apply("first", "worker-a", first.clone());
    let members = |view: &Value, key: &str| {
        view["boards"]["list"]
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["key"] == key)
            .unwrap()["goals"]
            .clone()
    };
    let home = w.show();
    assert_eq!(members(&home, "area:ac:board"), json!(["ws-home-mission"]));
    assert_eq!(members(&home, "area:other-repo:board"), json!([]));
    assert_eq!(home["boards"]["no_area"], json!({"goals":1,"threads":2}));
    w.apply(
        "second-place",
        "commander",
        placement("second", "board", None),
    );
    w.apply(
        "correct",
        "commander",
        placement("home", "conversation", Some("first")),
    );
    assert_eq!(w.apply("first", "worker-a", first), receipt);
    let corrected = w.show();
    assert_eq!(members(&corrected, "area:ac:board"), json!([]));
    assert_eq!(
        members(&corrected, "area:ac:conversation"),
        json!(["ws-home-mission"])
    );
    w.apply(
        "restore",
        "worker-a",
        placement("home", "board", Some("correct")),
    );
    w.reject(
        "stale",
        "commander",
        placement("home", "company", Some("first")),
    );
    w.stop();
    w.start();
    let latest = w.show();
    assert_eq!(
        latest["goals"][0]["area"],
        json!({"id":"board","key":"restore","actor":"worker-a","reason":"Reader navigation."})
    );
    assert_eq!(
        members(&latest, "area:other-repo:board"),
        json!(["ws-second-mission"])
    );
    assert_eq!(latest["boards"]["no_area"], json!({"goals":0,"threads":1}));
    for field in ["missions", "tasks", "entries"] {
        assert_eq!(latest["journal"][field], before["journal"][field]);
    }
    let tag = state(&w, "none").1;
    fs::remove_file(&catalogs).unwrap();
    assert_eq!(state(&w, &tag).0, 200);
    let missing = w.show();
    assert_eq!(missing["goals"][1]["area"]["key"], "second-place");
    assert_eq!(missing["boards"]["no_area"], json!({"goals":1,"threads":2}));
    fs::write(
        &catalogs,
        format!("{catalog}  - id: board\n    name: Duplicate\n"),
    )
    .unwrap();
    w.reject(
        "duplicate",
        "commander",
        placement("second", "board", Some("second-place")),
    );
    let ambiguous = w.show();
    assert_eq!(ambiguous["boards"]["no_area"], missing["boards"]["no_area"]);
    assert!(
        !ambiguous["boards"]["list"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["key"] == "area:other-repo:board")
    );
    fs::write(&catalogs, catalog).unwrap();
    assert_eq!(
        members(&w.show(), "area:other-repo:board"),
        json!(["ws-second-mission"])
    );
}

#[path = "stats_refresh.rs"]
mod stats_refresh;

#[path = "device_read.rs"]
mod device_read;
