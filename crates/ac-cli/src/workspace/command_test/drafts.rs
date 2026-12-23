use super::Workspace;
use serde_json::{Value, json};

/// One request to the draft routes: its status and JSON body.
fn call(
    w: &Workspace,
    actor: &str,
    method: &str,
    route: &str,
    body: Option<Value>,
) -> (u16, Value) {
    let token = std::fs::read_to_string(w.credential(actor)).unwrap();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let url = format!("{}/api/drafts/{route}", w.endpoint);
    let authorization = format!("Bearer {}", token.trim());
    let mut response = match body {
        Some(body) => agent
            .put(&url)
            .header("authorization", &authorization)
            .send_json(body),
        None if method == "DELETE" => agent
            .delete(&url)
            .header("authorization", &authorization)
            .call(),
        None => panic!("{method}"),
    }
    .unwrap();
    let status = response.status().as_u16();
    (
        status,
        response.body_mut().read_json().unwrap_or(Value::Null),
    )
}

fn keep(w: &Workspace, actor: &str, id: &str, revision: u64, command: &Value) -> (u16, Value) {
    let body = json!({"revision":revision,"command":command});
    call(w, actor, "PUT", id, Some(body))
}

fn remove(w: &Workspace, actor: &str, id: &str, revision: u64) -> (u16, Value) {
    call(
        w,
        actor,
        "DELETE",
        &format!("{id}?revision={revision}"),
        None,
    )
}

#[test]
fn a_draft_is_its_authors_alone_stays_out_of_the_message_record_and_leaves_exactly_as_stored() {
    let w = Workspace::new();
    w.open();
    let journal = w.hold_revision();
    for session in ["worker-a", "worker-b"] {
        let observation = json!({
            "session": session,
            "receiver": "unconfigured",
            "label": "Unconfigured",
            "detail": "Fixture baseline",
            "observed_at": "2000-01-01T00:00:00.000Z",
            "refused": []
        });
        journal
            .execute(
                "INSERT INTO workspace_receivers(session,document) VALUES (?1,?2) ON CONFLICT(session) DO UPDATE SET document=excluded.document",
                rusqlite::params![session, observation.to_string()],
            )
            .unwrap();
    }
    journal.execute_batch("COMMIT").unwrap();
    drop(journal);
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    let before = w.show();
    let note = |body: &str| json!({"operation":"comment","thread":thread,"body":body});

    let (status, kept) = keep(&w, "commander", "draft-1", 0, &note("Written on the phone"));
    assert_eq!((status, &kept["revision"]), (200, &json!(1)));
    let view = w.show();
    assert_eq!(view["drafts"], json!([kept]));
    assert_eq!(view["drafts"][0]["command"], note("Written on the phone"));
    for field in ["comments", "threads", "questions", "goals"] {
        assert_eq!(view[field], before[field], "a draft changes no {field}");
    }
    // `receivers` is the delivery clock's own reading of each pane; it changes with time alone.
    let sent = |view: &Value| {
        let mut delivery = view["delivery"].clone();
        delivery.as_object_mut().unwrap().remove("receivers");
        delivery
    };
    assert_eq!(sent(&view), sent(&before), "a draft changes no delivery");
    let receivers = |view: &Value| {
        view["delivery"]["receivers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|receiver| {
                let mut stable = receiver.clone();
                let fields = stable.as_object_mut().unwrap();
                for changing in ["receiver", "label", "detail", "observed_at"] {
                    fields.remove(changing);
                }
                stable
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        receivers(&view),
        receivers(&before),
        "a draft changes no receiver session or refused message"
    );
    assert_eq!(view["journal"]["entries"], before["journal"]["entries"]);
    assert_eq!(w.show_as("worker-a")["drafts"], json!([]));

    let theirs = keep(&w, "worker-a", "draft-1", 1, &note("Taken"));
    assert_eq!(theirs.0, 409, "{theirs:?}");
    assert_eq!(theirs.1["error"], "This draft belongs to another identity");
    assert_eq!(remove(&w, "worker-a", "draft-1", 1).0, 409);
    w.reject("draft-1", "worker-a", note("Written on the phone"));
    assert_eq!(keep(&w, "commander", "draft-1", 0, &note("Stale")).0, 409);
    assert_eq!(remove(&w, "commander", "draft-1", 7).0, 409);
    assert_eq!(w.show()["drafts"], json!([kept]));

    let (status, changed) = keep(
        &w,
        "commander",
        "draft-1",
        1,
        &note("Changed on the desktop"),
    );
    assert_eq!((status, &changed["revision"]), (200, &json!(2)));
    assert_eq!(changed["written_at"], kept["written_at"]);
    let second = keep(
        &w,
        "commander",
        "draft-2",
        0,
        &json!({"operation":"discuss","target":{"kind":"main"},"body":"A new post-it","follow_up":null,"session":null}),
    );
    assert_eq!(second.0, 200);
    let ids = |view: &Value| -> Vec<Value> {
        let drafts = view["drafts"].as_array().unwrap().iter();
        drafts.map(|draft| draft["id"].clone()).collect()
    };
    assert_eq!(ids(&w.show()), [json!("draft-1"), json!("draft-2")]);

    for refused in [
        json!({"operation":"comment","thread":thread,"body":"  "}),
        json!({"operation":"comment","thread":"no-thread","body":"Lost"}),
        json!({"operation":"amend","thread":thread,"comment":"request","body":"Not a draft"}),
    ] {
        assert_eq!(keep(&w, "commander", "draft-3", 0, &refused).0, 409);
    }
    assert_eq!(
        keep(&w, "commander", "request", 0, &note("Reuses a key")).0,
        409
    );

    w.reject("draft-1", "commander", note("Written on the phone"));
    assert_eq!(ids(&w.show()), [json!("draft-1"), json!("draft-2")]);
    w.apply("draft-1", "commander", note("Changed on the desktop"));
    let view = w.show();
    assert_eq!(ids(&view), [json!("draft-2")], "a sent draft is gone");
    let sent = view["comments"].as_array().unwrap().last().unwrap();
    assert_eq!(
        (&sent["id"], &sent["body"]),
        (&json!("draft-1"), &json!("Changed on the desktop"))
    );
    assert_eq!(
        keep(&w, "commander", "draft-1", 0, &note("Again")).1["error"],
        "A request was already recorded under this id; keep the draft under a new one"
    );

    assert_eq!(remove(&w, "commander", "draft-2", 1).0, 200);
    assert_eq!(
        remove(&w, "commander", "draft-2", 1).0,
        200,
        "gone stays gone"
    );
    assert_eq!(w.show()["drafts"], json!([]));
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let logged: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM workspace_requests WHERE request LIKE '%A new post-it%' OR request LIKE '%Written on the phone%'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        logged, 0,
        "a removed or replaced draft leaves no text behind"
    );
}

#[test]
fn one_identity_keeps_at_most_two_hundred_drafts() {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    let note = json!({"operation":"comment","thread":thread,"body":"One more"});
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    for index in 0..199 {
        db.execute(
            "INSERT INTO workspace_drafts(id,owner,revision,command,written_at,revised_at) VALUES (?1,'commander',1,?2,'','')",
            rusqlite::params![format!("filled-{index}"), note.to_string()],
        )
        .unwrap();
    }
    assert_eq!(keep(&w, "commander", "last", 0, &note).0, 200);
    let full = keep(&w, "commander", "over", 0, &note);
    assert_eq!(full.0, 409);
    assert_eq!(
        full.1["error"],
        "This identity keeps the most drafts allowed; send or remove some first"
    );
    assert_eq!(
        keep(&w, "commander", "last", 1, &note).0,
        200,
        "a kept draft still changes"
    );
    assert_eq!(
        keep(&w, "worker-a", "theirs", 0, &note).0,
        200,
        "the bound is each identity's own"
    );
}
