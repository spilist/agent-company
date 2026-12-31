use super::*;

#[test]
fn linked_from_reads_each_current_mention_and_the_pages() {
    let w = Workspace::new();
    w.accepted();
    w.apply("page", "worker-a", w.proposal("Recovery result", None));
    w.apply("publication", "commander", w.publish("page"));
    let say = |key: &str, body: &str| {
        w.apply(
            key,
            "commander",
            json!({"operation":"comment","thread":"ws-request-task","body":body}),
        );
    };
    say("lower", "the recovery result is not named here");
    say("named", "Read Recovery result first.");
    say("dropped", "Recovery result was named here.");
    let digest = |id: &str| {
        let shown = w.show();
        let rows = shown["comments"].as_array().unwrap();
        rows.iter().find(|c| c["id"] == id).unwrap()["source"]["snapshot"].clone()
    };
    w.apply("amended", "commander", json!({"operation":"amend","thread":"ws-request-task","comment":"dropped","body":"Nothing is named.","expected_digest":digest("dropped")}));
    let find = |query: &str| -> Vec<String> {
        let (status, body) = read_headers(&w, "commander", &format!("find?{query}"), &[]);
        assert_eq!(status, 200);
        let found: Value = serde_json::from_slice(&body).unwrap();
        let rows = found["matches"].as_array().unwrap().iter();
        rows.map(|row| {
            row["id"]
                .as_str()
                .or(row["page"].as_str())
                .unwrap()
                .to_owned()
        })
        .collect()
    };
    assert_eq!(find("text=recovery%20result"), ["lower"]);
    let linked = find("text=Recovery%20result&links=all");
    assert!(linked.contains(&"named".to_owned()), "{linked:?}");
    assert!(
        !linked.iter().any(|id| id == "lower" || id == "dropped"),
        "{linked:?}"
    );
    let content = w.proposal("Recovery result", None)["markdown"]
        .as_str()
        .unwrap()
        .to_owned();
    let word = content
        .split_whitespace()
        .last()
        .unwrap()
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_owned();
    assert_eq!(find(&format!("text={word}&links=pages")), ["publication"]);
}

#[test]
fn the_latest_reply_is_an_ordinary_one_behind_a_relay_and_its_answer() {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    for (key, actor) in [
        ("early", "worker-a"),
        ("newest", "worker-a"),
        ("mcp-one", "worker-a"),
        ("told", "worker-a"),
        ("own-1", "commander"),
        ("own-2", "commander"),
    ] {
        w.apply(
            key,
            actor,
            json!({"operation":"comment","thread":thread,"body":format!("Said {key}")}),
        );
    }
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute("UPDATE workspace_comments SET source=json_set(source,'$.record.relay',json('true')) WHERE id='mcp-one'", []).unwrap();
    db.execute("INSERT INTO workspace_message_outcomes(id,thread,source,kind,reference) VALUES ('told',?1,'mcp-one','answered','told')", [&thread]).unwrap();
    let screen = board(&w, &[REFRESH]);
    let shown: Vec<&str> = screen["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["id"].as_str())
        .collect();
    for id in ["newest", "mcp-one", "told"] {
        assert!(shown.contains(&id), "{id} in {shown:?}");
    }
}

#[test]
fn a_change_is_sent_only_to_the_reader_of_the_answer_it_starts_from() {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    let read = |actor: &str, base: &str| -> (String, Value) {
        let headers = [("ac-view", "board"), ("ac-refresh", "1"), ("ac-base", base)];
        let mut response = with_headers(&w, actor, "state", &headers);
        let name = response.headers()["ac-base"].to_str().unwrap().to_owned();
        (name, response.body_mut().read_json().unwrap())
    };
    let (base, whole) = read("commander", "none");
    assert_eq!(whole["screen"], true);
    let body = json!({"operation":"comment","thread":thread,"body":"One more"});
    w.apply("one-more", "commander", body);
    assert_eq!(read("worker-a", &base).1["screen"], true);
    let (next, changed) = read("commander", &base);
    assert!(changed["change"]["o"]["comments"].is_object(), "{changed}");
    assert_ne!(next, base);
}

fn recent(w: &Workspace, actor: &str, headers: &[(&str, &str)]) -> Value {
    let mut response = with_headers(w, actor, "state", headers);
    response.body_mut().read_json::<Value>().unwrap()["recent"].take()
}

fn said(w: &Workspace, id: &str) -> Value {
    let rows = recent(w, "commander", &[("ac-view", "first")])["said"].take();
    let row = rows.as_array().unwrap().iter().find(|row| row["id"] == id);
    row.unwrap_or_else(|| panic!("{id} in {rows}")).clone()
}

const TASK: &str = "ws-request-task";

fn say(w: &Workspace, key: &str, actor: &str, more: Value) {
    let mut body = json!({"operation":"comment","thread":TASK,"body":format!("Said {key}")});
    let more = more.as_object().unwrap().clone();
    body.as_object_mut().unwrap().extend(more);
    w.apply(key, actor, body);
}

fn amend(w: &Workspace, key: &str, actor: &str, comment: &str) {
    let body = json!({"operation":"amend","thread":TASK,"comment":comment,"body":format!("Now {comment}")});
    w.apply(key, actor, body);
}

fn seen(w: &Workspace, comment: &str, version: &Value) {
    let sent = w
        .http
        .put(format!("{}/api/answer-read", w.endpoint))
        .header("authorization", w.authorization("commander"))
        .send_json(json!([comment, version]));
    assert_eq!(sent.unwrap().status(), 200);
}

#[test]
fn each_of_my_messages_keeps_the_answer_to_it_as_it_reads_now() {
    let w = Workspace::new();
    w.open();
    let answer = |id: &str| said(&w, id)["answer"]["id"].clone();
    say(&w, "a", "commander", json!({}));
    say(&w, "soon", "worker-b", json!({}));
    say(&w, "to-a", "worker-a", json!({"in_reply_to":"a"}));
    say(&w, "unrelated", "worker-a", json!({}));
    assert_eq!(answer("a"), "to-a", "a recorded reply wins over both notes");
    say(&w, "b", "commander", json!({}));
    say(&w, "landed", "worker-a", json!({}));
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute("UPDATE workspace_comments SET source=json_set(source,'$.kind','landing_review') WHERE id='landed'", []).unwrap();
    amend(&w, "landed-now", "worker-a", "landed");
    say(&w, "ask", "worker-b", json!({}));
    db.execute("UPDATE workspace_requests SET request=json_set(request,'$.command.request_reply',json('true')) WHERE key='ask'", []).unwrap();
    assert_eq!(answer("b"), Value::Null, "no record, no question to a peer");
    say(&w, "from-main", "worker-a", json!({}));
    say(&w, "newer", "worker-b", json!({}));
    assert_eq!(
        (answer("a"), answer("b")),
        (json!("to-a"), json!("from-main"))
    );

    let version = |id: &str| said(&w, id)["answer"]["version"].clone();
    let unseen = |id: &str| said(&w, id)["answer"]["unseen"].clone();
    seen(&w, "to-a", &version("a"));
    assert_eq!((unseen("a"), unseen("b")), (json!(false), json!(true)));
    amend(&w, "corrected", "worker-a", "to-a");
    assert_eq!(said(&w, "a")["answer"]["text"], "Now to-a");
    assert_eq!(unseen("a"), true, "a corrected answer is new");
    seen(&w, "to-a", &version("a"));
    assert_eq!(unseen("a"), false);
    say(&w, "again", "worker-a", json!({"in_reply_to":"a"}));
    assert_eq!(
        (answer("a"), answer("b")),
        (json!("again"), json!("from-main"))
    );

    amend(&w, "a-now", "commander", "a");
    assert_eq!(
        (answer("a"), answer("b")),
        (Value::Null, json!("from-main"))
    );
    assert_eq!(said(&w, "a")["text"], "Now a");
    say(&w, "after", "worker-a", json!({}));
    assert_eq!(
        (answer("a"), answer("b")),
        (json!("after"), json!("from-main"))
    );
    for (key, reply) in [("relink-1", "again"), ("relink-2", "to-a")] {
        w.apply(key, "worker-a", json!({"operation":"message_outcome","thread":TASK,"source":"a","kind":"answered","reference":reply}));
        assert_eq!(answer("a"), reply, "the newest link, whatever it names");
    }
    let why = json!({"in_reply_to":"b","outcome":"declined","reason":"That machine is retired."});
    say(&w, "refused", "worker-a", why);
    assert_eq!(answer("b"), "refused");
    amend(&w, "b-now", "commander", "b");
    assert_eq!(answer("b"), Value::Null);
    say(&w, "c", "commander", json!({}));
    say(&w, "d", "commander", json!({}));
    amend(&w, "c-now", "commander", "c");
    say(&w, "to-edit", "worker-a", json!({}));
    assert_eq!((answer("c"), answer("d")), (json!("to-edit"), Value::Null));
    say(&w, "e", "commander", json!({}));
    let digest = w.show()["owed_replies"][0]["digest"].clone();
    w.apply("close", "worker-a", json!({"operation":"resolve_reply","thread":TASK,"source":"e","digest":digest,"reason":"Done in person."}));
    say(&w, "unrelated-2", "worker-a", json!({}));
    let closed = &said(&w, "e")["answer"];
    assert_eq!(
        (&closed["id"], &closed["text"]),
        (&json!("e"), &json!("Closed: Done in person."))
    );
}

#[test]
fn every_view_carries_the_same_rows_and_a_relay_stands_apart_and_is_no_answer() {
    let w = Workspace::new();
    w.open();
    let main = json!({"operation":"discuss","target":{"kind":"main"},"body":"An older matter","session":"worker-a"});
    w.apply("main", "commander", main);
    say(&w, "asked", "commander", json!({}));
    assert_eq!(said(&w, "asked")["owner"], "worker-a");
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("manage", "commander", json!({"operation":"grant","session":"worker-a","scope":{"kind":"company"},"capabilities":["work","manage"],"source":source,"reason":"Fixture questions"}));
    let shown = w.show();
    let rows = shown["threads"].as_array().unwrap();
    let basis = &rows.iter().find(|t| t["id"] == TASK).unwrap()["basis"];
    w.apply("which", "worker-a", json!({"operation":"question","thread":TASK,"basis":basis,"body":"Which one?","options":["One"],"respondent":"worker-b","affects":[],"supersedes":null}));
    let whole = [("ac-view", "board"), ("ac-refresh", "1")];
    let rows = recent(&w, "commander", &whole);
    assert_eq!(rows, recent(&w, "commander", &[("ac-view", "first")]));
    let scoped = [
        whole[0],
        whole[1],
        ("ac-scope", "other"),
        ("ac-base", "older"),
    ];
    assert_eq!(rows, recent(&w, "commander", &scoped));
    let row = &rows["said"][0];
    let work = json!([{"task":TASK,"phase":"ready","undecided":true}]);
    assert_eq!((&row["id"], &row["work"]), (&json!("asked"), &work));
    assert_eq!(row["about"], "Recover browser intent");
    assert_eq!(rows["said"][1]["id"], "main");
    let shown = w.show();
    let rows = shown["threads"].as_array().unwrap();
    let basis = &rows.iter().find(|t| t["id"] == TASK).unwrap()["basis"];
    w.apply(
        "one",
        "worker-b",
        json!({"operation":"answer","thread":TASK,"question":"which","basis":basis,"body":"One"}),
    );
    assert_eq!(said(&w, "asked")["answer"], Value::Null);

    for n in 0..51 {
        say(&w, &format!("order-{n}"), "commander", json!({}));
        say(&w, &format!("mcp-{n}"), "worker-b", json!({}));
    }
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute("UPDATE workspace_comments SET source=json_set(source,'$.record.relay',json('true')) WHERE id GLOB 'mcp-*'", []).unwrap();
    let rows = recent(&w, "commander", &whole)["said"].take();
    let rows = rows.as_array().unwrap();
    let (relays, own): (Vec<_>, Vec<_>) = rows.iter().partition(|r| r["relayed"].is_string());
    let last = |rows: &[&Value]| (rows.len(), rows[49]["id"].clone());
    assert_eq!(last(&relays), (50, json!("mcp-1")));
    assert_eq!(last(&own), (50, json!("order-1")));
    assert!(rows.iter().all(|row| row["answer"].is_null()), "{rows:?}");
    assert!(relays.iter().all(|row| row["work"].is_null()), "{rows:?}");
}

#[test]
fn a_view_of_one_session_shows_no_words_of_a_conversation_it_leaves_out() {
    let w = Workspace::new();
    w.open();
    let talk = |key: &str, session: &str| {
        let body = json!({"operation":"discuss","target":{"kind":"main"},"body":format!("Asked {key}"),"session":session});
        w.apply(key, "commander", body)["result"]["thread"].clone()
    };
    let (own, other) = (talk("own", "worker-b"), talk("other", "worker-a"));
    for (key, thread) in [("reply-own", &own), ("reply-other", &other)] {
        let body = json!({"operation":"comment","thread":thread,"body":format!("Told {key}")});
        w.apply(key, "worker-b", body);
    }
    for actor in ["commander", "worker-b"] {
        let (status, body) =
            read_headers(&w, actor, "state?session=worker-b", &[("ac-view", "first")]);
        assert_eq!(status, 200);
        let view: Value = serde_json::from_slice(&body).unwrap();
        let said = view["recent"]["said"].to_string();
        assert!(said.contains("Told reply-own"), "{actor}: {said}");
        for left in ["Asked other", "Told reply-other"] {
            assert!(!said.contains(left), "{actor} reads {left}: {said}");
        }
    }
}

#[test]
fn recent_takes_an_answer_and_work_by_their_own_record_over_the_message_they_follow() {
    let w = Workspace::new();
    let main = start(&w);
    let row = |id: &str| said(&w, id);
    w.apply(
        "reply",
        "worker-a",
        json!({"operation":"comment","thread":main,"body":"On it."}),
    );
    w.apply("vow", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will verify it.","deadline":"2999-12-20T00:00:00Z"}));
    w.apply("soon", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will read it.","deadline":"2999-12-20T00:00:00Z"}));
    let more = json!({"operation":"comment","thread":main,"body":"And the other one?"});
    w.apply("other", "commander", more);
    w.apply("read", "worker-a", json!({"operation":"resolve_promise","thread":main,"promise":"soon","evidence":"reply","reason":null}));
    assert_eq!(row("other")["answer"], Value::Null, "a machine line");
    assert_eq!(row("intent")["answer"]["id"], "reply");
    w.apply("kept", "worker-a", json!({"operation":"promise","thread":main,"source":"other","body":"That one too.","deadline":"2999-12-20T00:00:00Z"}));
    assert_eq!(
        (&row("other")["promises"], &row("intent")["promises"]),
        (&json!(["kept"]), &json!(["vow"]))
    );
    w.apply("done", "worker-a", json!({"operation":"resolve_promise","thread":main,"promise":"kept","evidence":"reply","reason":null}));
    assert_eq!(row("other")["answer"]["id"], "kept", "not the machine line");
    w.apply("unvow", "worker-a", json!({"operation":"resolve_promise","thread":main,"promise":"vow","evidence":null,"reason":"The service is gone."}));
    w.apply(
        "really",
        "worker-a",
        json!({"operation":"comment","thread":main,"body":"Done."}),
    );
    assert_eq!(row("other")["answer"]["id"], "really", "over the promise");
    w.apply("again", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"Once more.","deadline":"2999-12-20T00:00:00Z"}));
    assert_eq!(row("intent")["promises"], json!(["again"]));
    assert_eq!(row("intent")["answer"]["id"], "unvow");
    let (_, task) = create_work(&w, &main);
    assert_eq!(row("other")["work"][0]["task"], task);
    assert_eq!(row("intent")["work"], Value::Null);
    w.apply("linked", "worker-a", json!({"operation":"message_outcome","thread":main,"source":"intent","kind":"work","reference":task}));
    assert_eq!(row("intent")["work"][0]["task"], task);
    assert_eq!(row("other")["work"], Value::Null);
    w.apply(
        "intent-now",
        "commander",
        json!({"operation":"amend","thread":main,"comment":"intent","body":"Something else."}),
    );
    let now = row("intent");
    assert_eq!(
        (&now["work"], &now["promises"]),
        (&Value::Null, &Value::Null)
    );
    let pending = || {
        let view = w.show();
        view["owed_replies"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["comment"] == "intent")
            .map(|r| r["digest"].clone())
    };
    let open = || {
        w.show()["main_brief"]["officer"]["left"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["comment"] == "intent")
    };
    let digest = pending().unwrap();
    assert!(open());
    let reply = |version: &Value| {
        json!({"operation":"comment","thread":main,"body":"Done.",
        "in_reply_to":"intent","reply_digest":version})
    };
    w.reject("wrong-version", "worker-a", reply(&json!("old")));
    w.reject("wrong-owner", "worker-b", reply(&digest));
    assert_eq!(pending(), Some(digest.clone()));
    w.apply("now-reply", "worker-a", reply(&digest));
    assert_eq!(pending(), None);
    assert!(!open());
    w.apply("stale", "worker-a", json!({"operation":"resolve_promise","thread":main,"promise":"again","evidence":null,"reason":"Asked otherwise."}));
    assert_eq!(row("intent")["answer"]["id"], "now-reply");
}
