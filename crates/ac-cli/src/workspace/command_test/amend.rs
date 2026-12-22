use super::*;

fn amend(thread: &str, comment: &str, body: &str) -> Value {
    json!({"operation":"amend","thread":thread,"comment":comment,"body":body})
}

#[test]
fn an_amended_message_keeps_its_original_and_reaches_a_receiver_that_held_it_once_as_a_correction()
{
    let own = || pane("%1", "codex", OWN, "idle", json!({}));
    let (w, stand, thread) = started(vec![]);
    let mut key = std::process::Command::new(env!("CARGO_BIN_EXE_ac"));
    key.args(["workspace", "key"]).arg(&w.store).arg("worker-a");
    assert!(key.output().unwrap().status.success());
    let before = w.show();
    let original = before["comments"][0].clone();
    w.reject("theirs", "worker-a", amend(&thread, "request", "Not mine"));
    w.reject(
        "same",
        "commander",
        amend(&thread, "request", original["body"].as_str().unwrap()),
    );
    w.reject(
        "elsewhere",
        "commander",
        amend("no-thread", "request", "Lost"),
    );

    w.apply(
        "fix-1",
        "commander",
        amend(&thread, "request", "Fixed first"),
    );
    let view = w.show();
    let message = &view["comments"][0];
    assert_eq!(message["body"], "Fixed first");
    assert_eq!(message["amended"]["original"], original["body"]);
    assert_eq!(message["amended"]["id"], "fix-1");
    assert_eq!(
        message["source"], original["source"],
        "the original stays the source"
    );
    assert_eq!(view["comments"].as_array().unwrap().len(), 1);
    let coverage = |view: &Value| view["threads"][0]["coverage"].clone();
    assert_eq!(coverage(&view)["count"], coverage(&before)["count"]);
    assert_ne!(
        coverage(&view)["digest"],
        coverage(&before)["digest"],
        "an amendment is new input"
    );
    assert_eq!(view["delivery"]["pending"][0]["count"], 1);

    stand.set(vec![own()]);
    let first = stand.post(200, 0);
    let text = first["text"].as_str().unwrap();
    assert!(
        text.contains(", message request:\n> Fixed first\n"),
        "{text}"
    );
    let view = w.show();
    assert!(view["delivery"]["attempts"][0]["messages"][0]["corrects"].is_null());
    assert_eq!(
        view["delivery"]["attempts"][0]["messages"][0]["digest"],
        view["comments"][0]["amended"]["digest"]
    );
    assert_eq!(view["comments"][0]["acknowledged_by"], json!(["worker-a"]));

    w.apply(
        "fix-2",
        "commander",
        amend(&thread, "request", "Fixed twice"),
    );
    let view = w.show();
    assert_eq!(
        view["comments"][0]["acknowledged_by"],
        json!([]),
        "the latest text is not held"
    );
    assert_eq!(view["delivery"]["pending"][0]["count"], 1);
    stand.answers(Some((409, super::refusal::INPUT_NOT_CLEAR)));
    sql(&w, EXPIRE);
    stand.post(409, 0);
    stand.answers(None);
    let second = stand.post(200, 1);
    let updated = &view["comments"][0];
    assert_eq!(updated["body"], "Fixed twice");
    assert_eq!(updated["amended"]["original"], original["body"]);
    let at = updated["amended"]["at"].as_str().unwrap();
    let text = second["text"].as_str().unwrap();
    let head = format!(
        ", message request, corrected by its author at {at} and replacing the text you were given:\n> Fixed twice\n"
    );
    assert!(text.contains(&head), "{text}");
    let view = w.show();
    let attempts = view["delivery"]["attempts"].as_array().unwrap();
    assert_eq!(attempts.len(), 2, "a refused correction leaves no attempt");
    assert_eq!(attempts[1]["messages"][0]["corrects"], 1);
    assert_eq!(view["comments"][0]["acknowledged_by"], json!(["worker-a"]));
    assert_eq!(view["delivery"]["pending"], json!([]));

    sql(&w, EXPIRE);

    say(&w, "worker-a", &thread, "mine");
    w.reject(
        "not-yours",
        "commander",
        amend(&thread, "mine", "Yours now"),
    );
    w.apply("fix-own", "worker-a", amend(&thread, "mine", "Mine, fixed"));
    let view = w.show();
    assert_eq!(view["comments"][0]["body"], "Fixed twice");
    assert_eq!(view["comments"][1]["body"], "Mine, fixed");
    stand.rounds();
    assert_eq!(
        stand.posts(200).len(),
        2,
        "an author is not sent its own correction"
    );
}

#[test]
fn a_hand_acknowledgement_names_the_text_it_read_so_a_later_text_still_arrives_once() {
    let own = || pane("%1", "codex", OWN, "idle", json!({}));
    let (w, stand, thread) = started(vec![own()]);
    let mut key = std::process::Command::new(env!("CARGO_BIN_EXE_ac"));
    key.args(["workspace", "key"]).arg(&w.store).arg("worker-a");
    assert!(key.output().unwrap().status.success());
    stand.post(200, 0);
    let original = w.show()["comments"][0]["source"]["snapshot"].clone();
    w.apply(
        "fix-1",
        "commander",
        amend(&thread, "request", "Fixed first"),
    );
    let read = |digest: &Value| json!({"operation":"acknowledge","thread":thread,"comment":"request","digest":digest});
    w.reject("read-nothing", "worker-a", read(&json!("0".repeat(64))));
    w.apply("read-original", "worker-a", read(&original));
    let view = w.show();
    assert_eq!(
        view["comments"][0]["acknowledged_by"],
        json!([]),
        "reading the original is not reading the correction"
    );
    assert_eq!(view["delivery"]["pending"][0]["count"], 1);
    sql(&w, EXPIRE);
    let correction = stand.post(200, 1);
    let text = correction["text"].as_str().unwrap();
    assert!(
        text.contains("replacing the text you were given:\n> Fixed first\n"),
        "{text}"
    );

    w.apply(
        "fix-2",
        "commander",
        amend(&thread, "request", "Fixed twice"),
    );
    let view = w.show();
    assert_eq!(view["delivery"]["pending"][0]["count"], 1);
    let latest = view["comments"][0]["amended"]["digest"].clone();
    w.apply("read-latest", "worker-a", read(&latest));
    let view = w.show();
    assert_eq!(
        view["comments"][0]["acknowledged_by"],
        json!(["worker-a"]),
        "an acknowledgement of the latest text holds it"
    );
    assert_eq!(view["delivery"]["pending"], json!([]));
}

#[test]
fn a_refused_first_text_amended_in_flight_leaves_again_as_a_first_text() {
    let own = || pane("%1", "codex", OWN, "idle", json!({}));
    let (w, stand, thread) = started(vec![]);
    let mut key = std::process::Command::new(env!("CARGO_BIN_EXE_ac"));
    key.args(["workspace", "key"]).arg(&w.store).arg("worker-a");
    assert!(key.output().unwrap().status.success());
    stand.holds(true);
    stand.answers(Some((409, super::refusal::INPUT_NOT_CLEAR)));
    stand.set(vec![own()]);
    stand.asked();
    w.apply(
        "fix-1",
        "commander",
        amend(&thread, "request", "Fixed first"),
    );
    stand.holds(false);
    stand.post(409, 0);
    stand.answers(None);
    let text = stand.post(200, 0)["text"].as_str().unwrap().to_owned();
    assert!(
        text.contains(", message request:\n> Fixed first\n"),
        "the refused original was never given, so nothing is corrected: {text}"
    );
}

#[test]
fn a_refused_attempt_never_takes_back_the_text_its_receiver_acknowledged_by_hand_meanwhile() {
    let own = || pane("%1", "codex", OWN, "idle", json!({}));
    let (w, stand, thread) = started(vec![]);
    let mut key = std::process::Command::new(env!("CARGO_BIN_EXE_ac"));
    key.args(["workspace", "key"]).arg(&w.store).arg("worker-a");
    assert!(key.output().unwrap().status.success());
    let original = w.show()["comments"][0]["source"]["snapshot"].clone();
    w.apply("fix", "commander", amend(&thread, "request", "Fixed"));
    stand.holds(true);
    stand.answers(Some((409, super::refusal::INPUT_NOT_CLEAR)));
    stand.set(vec![own()]);
    stand.asked();
    let latest = w.show()["comments"][0]["amended"]["digest"].clone();
    let read = |digest: &Value| json!({"operation":"acknowledge","thread":thread,"comment":"request","digest":digest});
    w.apply("read-latest", "worker-a", read(&latest));
    w.apply("read-original", "worker-a", read(&original));
    stand.holds(false);
    stand.post(409, 0);
    until("the refused attempt to be taken back", || {
        let attempts = w.show()["delivery"]["attempts"].clone();
        attempts.as_array().unwrap().is_empty().then_some(())
    });
    let view = w.show();
    assert_eq!(
        view["comments"][0]["acknowledged_by"],
        json!(["worker-a"]),
        "the refusal leaves the latest text acknowledged by hand held"
    );
    assert_eq!(view["delivery"]["pending"], json!([]));
    stand.answers(None);
    stand.rounds();
    assert_eq!(stand.posts(200), Vec::<Value>::new(), "nothing is typed");
}

#[test]
fn an_amendment_belongs_to_its_message_conversation_and_moment_and_is_never_blank() {
    let (w, _stand, thread) = started(vec![]);
    let other = w.apply(
        "other",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Elsewhere","session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    w.reject(
        "wrong-conversation",
        "commander",
        amend(&other, "request", "Moved"),
    );
    w.reject("blank", "commander", amend(&thread, "request", " \n "));
    let receipt = w.apply("fix", "commander", amend(&thread, "request", "Fixed"));
    assert_eq!(
        w.show()["comments"][0]["amended"]["at"],
        receipt["recorded_at"]
    );
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let stored: (String, String, String) = db
        .query_row(
            "SELECT json_extract(source,'$.record.amends'),json_extract(source,'$.timestamp'),recorded_at FROM workspace_amendments WHERE id='fix'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    let at = receipt["recorded_at"].as_str().unwrap().to_owned();
    assert_eq!(stored, ("request".into(), at.clone(), at));
}

#[test]
fn reports_only_after_reading_each_required_task_message() {
    for engine in ["codex", "opencode"] {
        check_report_reads(engine);
    }
}

fn check_report_reads(engine: &str) {
    let (mut w, stand, task) = begun(engine, vec![]);
    delivery_relief::bind_main(&w);
    let first = w.show()["comments"][0].clone();
    w.apply("work","commander",json!({"operation":"grant","session":"worker-a","scope":{"kind":"company"},"capabilities":["work"],"source":first["source"],"reason":"Read corrections"}));
    w.apply("instruction","worker-c",json!({"operation":"comment","thread":task,"body":"Use blue"}));
    let old = w.show()["comments"][1].clone();
    w.apply(
        "take",
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis()}),
    );
    let report = json!({"operation":"report","task":task,"expected":w.basis(),"sortie":"ws-take","summary":"Done.","evidence":[{"reference":"fixture","observation":"Read."}]});
    let read = |row: &Value| json!({"operation":"acknowledge","thread":row["thread"],"comment":row["id"],"digest":row["amended"].get("digest").unwrap_or(&row["source"]["snapshot"])});
    // Main edits an older instruction, then leaves the role before delivery.
    w.apply("change", "worker-c", amend(&task, "instruction", "Use green"));
    w.apply("rotate","commander",json!({"operation":"revoke_commission","commission":"main-duty","reason":"Rotate main"}));
    stand.set(vec![pane("%1", engine, OWN, "idle", json!({}))]);
    stand.post(200, 0);
    assert_eq!(w.show()["delivery"]["pending"], json!([]));
    stand.set(vec![]);
    w.apply("read-old", "worker-a", read(&old));
    w.stop();
    w.start();
    let refused = w.command("done", "worker-a", report.clone()).output().unwrap();
    assert_eq!(refused.status.code(), Some(2));
    let reason = String::from_utf8_lossy(&refused.stderr);
    assert!(reason.contains("instruction on ") && reason.contains("amended.digest"), "{reason}");
    assert_eq!(reason.contains("request on "), engine == "opencode", "{reason}");
    if engine == "opencode" {
        w.apply("read-first", "worker-a", read(&first));
    }
    let latest = w.show()["comments"][1].clone();
    assert_eq!(latest["body"], "Use green");
    w.apply("read-new", "worker-a", read(&latest));
    // A second task conversation arrives after the last read.
    w.apply("side","commander",json!({"operation":"discuss","target":{"kind":"task","id":task},"session":"worker-a","body":"Include the date"}));
    w.reject("done", "worker-a", report.clone());
    let side = w.show()["comments"][2].clone();
    assert_eq!(side["body"], "Include the date");
    w.apply("read-side", "worker-a", read(&side));
    w.apply("read-side", "worker-a", read(&side));
    assert_eq!(w.show()["delivery"]["pending"], json!([]));
    w.apply("done", "worker-a", report);
}

#[test]
fn a_stale_expected_digest_is_refused_until_the_current_text_is_read() {
    let (w, _stand, thread) = started(vec![]);
    let original = w.show()["comments"][0].clone();
    let digest = original["source"]["snapshot"].as_str().unwrap().to_owned();
    w.apply("fix-1", "commander", amend(&thread, "request", "Fixed first"));
    w.reject(
        "stale-save",
        "commander",
        json!({"operation":"amend","thread":thread,"comment":"request","body":"Stale save","expected_digest":digest}),
    );
    let view = w.show();
    assert_eq!(view["comments"][0]["body"], "Fixed first");
    let latest = view["comments"][0]["amended"]["digest"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply(
        "current-save",
        "commander",
        json!({"operation":"amend","thread":thread,"comment":"request","body":"Fixed second","expected_digest":latest}),
    );
    let view = w.show();
    assert_eq!(view["comments"][0]["body"], "Fixed second");
    assert_eq!(view["comments"][0]["amended"]["original"], original["body"]);
}

#[test]
fn a_correction_stored_before_the_expected_digest_existed_replays_to_its_receipt() {
    let (w, _stand, thread) = started(vec![]);
    let fix = amend(&thread, "request", "Fixed once");
    let receipt = w.apply("fix-1", "commander", fix.clone());
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let columns: Vec<String> = db
        .prepare("SELECT name FROM pragma_table_info('workspace_requests')")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let holds = |column: &String| {
        db.query_row(
            &format!("SELECT count(*) FROM workspace_requests WHERE instr(CAST({column} AS TEXT),'expected_digest')>0"),
            [],
            |row| row.get::<_, i64>(0),
        )
        .unwrap()
    };
    assert_eq!(columns.iter().map(holds).sum::<i64>(), 0, "{columns:?}");
    assert_eq!(w.apply("fix-1", "commander", fix), receipt);
}
