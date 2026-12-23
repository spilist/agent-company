use super::Workspace;
use rusqlite::Connection;
use serde_json::{Value, json};

#[test]
fn what_a_newer_build_stores_for_an_officer_stand_in_is_kept_and_gives_no_authority() {
    let mut w = Workspace::new();
    w.open();
    let source = w.show()["comments"][0]["source"].clone();
    let grant = |key: &str, session: &str, capabilities: Value| {
        w.apply(key,"commander",json!({"operation":"grant","session":session,"scope":{"kind":"company"},"capabilities":capabilities,"source":source,"reason":"Fixture"}));
    };
    grant("officer", "worker-b", json!(["create"]));
    grant(
        "wide",
        "worker-b",
        json!(["work", "manage", "assess", "publish"]),
    );
    let discuss = json!({"operation":"discuss","target":{"kind":"main"},"body":"Good morning.","session":null});
    let thread = w.apply("control", "worker-b", discuss.clone())["result"]["thread"].clone();
    let words = json!({"operation":"comment","thread":thread,"body":"Words."});
    w.apply("words", "commander", words);
    let reply = json!({"operation":"comment","thread":thread,"body":"Main must decide."});
    w.apply("reply", "worker-b", reply.clone());
    let switch = |expected: u64| json!({"operation":"seat_loop","enabled":false,"skip":["codex"],"reason":"Fixture","expected":expected});
    w.apply("switch", "commander", switch(0));

    w.stop();
    let path = w.store.join("journal.sqlite3");
    let open = || {
        let db = Connection::open(&path).unwrap();
        db.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
        db
    };
    open()
        .execute_batch(
            r#"UPDATE workspace_grants SET document=json_set(document,'$.capabilities',json('["stand_in","create"]')) WHERE id='officer';
            UPDATE workspace_requests SET request=json_set(request,'$.command.capabilities',json('["stand_in","create"]')) WHERE key='officer';
            UPDATE workspace_requests SET request=json_set(request,'$.command.stand_in_wakes',40) WHERE key='switch';
            UPDATE workspace_requests SET request=json_set(request,'$.command.in_reply_to','words','$.command.reply_digest',(SELECT digest FROM workspace_comments WHERE id='words'),'$.command.outcome','handed_over') WHERE key='reply';
            INSERT INTO workspace_message_outcomes(id,thread,source,kind,reference) SELECT 'reply',thread,'words','handed_over','reply' FROM workspace_comments WHERE id='reply';
            INSERT INTO workspace_settings(key,value) VALUES ('stand_in_wakes',40),('stand_in_quiet_minutes',10),('stand_in_unlocked:officer',1);
            INSERT INTO workspace_requests(key,request,receipt) SELECT 'wake-officer-0-1',json_object('key','wake-officer-0-1','actor','worker-b','command',json_object('operation','wake','thread',thread,'comment','words','digest',digest)),json_object('key','wake-officer-0-1','actor','worker-b','recorded_at',recorded_at) FROM workspace_comments WHERE id='words';
            INSERT INTO workspace_receivers(session,document) VALUES ('worker-b','{"session":"worker-b","receiver":"unmatched","detail":"","observed_at":"2026-12-22T00:00:00.000Z","unseen_since":"2026-12-21T00:00:00.000Z"}');"#,
        )
        .unwrap();
    let stored = || -> Vec<String> {
        open()
            .prepare(
                "SELECT document FROM workspace_grants WHERE id='officer'
                 UNION ALL SELECT request||receipt FROM workspace_requests WHERE key IN ('officer','switch','reply','wake-officer-0-1')
                 UNION ALL SELECT kind||source||reference FROM workspace_message_outcomes WHERE id='reply'
                 UNION ALL SELECT key||value FROM workspace_settings WHERE key LIKE 'stand_in_%'
                 UNION ALL SELECT document FROM workspace_receivers WHERE session='worker-b'",
            )
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    };
    let before = stored();
    assert_eq!(before.len(), 10);
    w.start();
    let view = w.show();
    let shown = view["grants"].as_array().unwrap().iter();
    let shown: Vec<_> = shown.filter(|g| g["id"] == "officer").collect();
    assert_eq!(shown[0]["capabilities"], json!(["stand_in", "create"]));
    let task = view["journal"]["tasks"][0]["id"].clone();
    for (key, command) in [
        ("b-discuss", discuss.clone()),
        ("b-comment", reply),
        (
            "b-take",
            json!({"operation":"take","task":task,"expected":w.basis()}),
        ),
        (
            "b-cancel",
            json!({"operation":"cancel","task":task,"expected":w.basis(),"reason":"No."}),
        ),
        (
            "b-review",
            json!({"operation":"comment","thread":task,"landing_review":true,"report":"r","body":"{}"}),
        ),
        (
            "b-observe",
            json!({"operation":"observe","valid_seconds":60,"readings":[]}),
        ),
        (
            "b-hold",
            json!({"operation":"hold","thread":task,"seconds":0,"reason":"Clear."}),
        ),
    ] {
        let out = w.command(key, "worker-b", command).output().unwrap();
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success() && error.contains("serves the session nothing"),
            "{key} {error}"
        );
    }
    let read = w
        .http
        .get(format!("{}/api/state?select=true", w.endpoint))
        .header("authorization", w.authorization("worker-b"))
        .config()
        .http_status_as_error(false)
        .build()
        .call();
    assert_eq!(read.unwrap().status(), 403, "it reads nothing either");
    let again = json!({"operation":"grant","session":"worker-a","scope":{"kind":"company"},"capabilities":["stand_in"],"source":source,"reason":"Fixture"});
    w.reject("again", "commander", again);
    w.apply("switch-again", "commander", switch(1));
    w.apply(
        "amended",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"More."}),
    );
    assert_eq!(stored(), before);

    w.apply(
        "unlock",
        "commander",
        json!({"operation":"revoke","grant":"officer","reason":"Fixture"}),
    );
    let wide = json!({"operation":"grant","session":"worker-b","scope":{"kind":"company"},"capabilities":["create"],"source":source,"reason":"Fixture"});
    w.apply("wider", "commander", wide);
    let out = w.command("still", "worker-b", discuss).output().unwrap();
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(error.contains("serves the session nothing"), "{error}");
}

#[test]
fn a_session_whose_authority_cannot_be_read_is_told_so_and_not_called_a_stand_in() {
    let mut w = Workspace::new();
    w.open();
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("wide", "commander", json!({"operation":"grant","session":"worker-b","scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Fixture"}));
    let read = |w: &Workspace| {
        let mut answer = w
            .http
            .get(format!("{}/api/state?select=true", w.endpoint))
            .header("authorization", w.authorization("worker-b"))
            .config()
            .http_status_as_error(false)
            .build()
            .call()
            .unwrap();
        (
            answer.status().as_u16(),
            answer.body_mut().read_to_string().unwrap(),
        )
    };
    assert_eq!(read(&w).0, 200);
    let broken = Connection::open(w.store.join("journal.sqlite3"))
        .unwrap()
        .execute(
            "UPDATE workspace_grants SET document='{\"stand_in\":0}' WHERE id='wide'",
            [],
        )
        .unwrap();
    assert_eq!(broken, 1);
    let (status, body) = read(&w);
    assert_eq!(status, 503, "{body}");
    assert!(
        body.contains("could not be checked") && !body.contains("stand_in"),
        "{body}"
    );
    w.stop();
}
