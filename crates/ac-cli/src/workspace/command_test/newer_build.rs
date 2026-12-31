use super::Workspace;
use rusqlite::Connection;
use serde_json::{Value, json};

fn read(w: &Workspace) -> (u16, String) {
    let mut answer = w.get("worker-b", "state?select=true", &[]);
    let body = answer.body_mut().read_to_string().unwrap();
    (answer.status().as_u16(), body)
}

#[test]
fn unreadable_grants_and_commissions_refuse_reads_without_exposing_authority() {
    let w = Workspace::new();
    w.open();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let intact: String = db
        .query_row(
            "SELECT document FROM workspace_grants WHERE id='grant-worker-b'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let write = |document: &str| {
        let update = "UPDATE workspace_grants SET document=?1 WHERE id='grant-worker-b'";
        assert_eq!(db.execute(update, [document]), Ok(1));
    };
    assert_eq!(read(&w).0, 200);
    write(r#"{"stand_in":0}"#);
    let (status, body) = read(&w);
    assert_eq!(status, 503, "{body}");
    assert!(
        body.contains("could not be checked") && !body.contains("stand_in"),
        "{body}"
    );
    write(&intact);
    let lost = "INSERT INTO workspace_commissions(id,role,document) VALUES('lost','main','{}')";
    assert_eq!(db.execute(lost, []), Ok(1));
    assert_eq!(read(&w).0, 503);
    let found = "DELETE FROM workspace_commissions WHERE id='lost'";
    assert_eq!(db.execute(found, []), Ok(1));
    assert_eq!(read(&w).0, 200);
}

#[test]
fn a_legacy_stand_in_needs_a_fresh_commander_unlock_that_survives_restart() {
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

    let path = w.store.join("journal.sqlite3");
    let open = || {
        let db = Connection::open(&path).unwrap();
        db.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
        db
    };
    assert_eq!(read(&w).0, 200);
    w.stop();
    open()
        .execute_batch(
            r#"DROP TABLE workspace_stand_in_wakes;
            PRAGMA user_version=30;
            UPDATE workspace_grants SET document=json_set(document,'$.capabilities',json('["stand_in","create"]')) WHERE id='officer';
            UPDATE workspace_requests SET request=json_set(request,'$.command.capabilities',json('["stand_in","create"]')) WHERE key='officer';
            UPDATE workspace_requests SET request=json_set(request,'$.command.stand_in_wakes',40) WHERE key='switch';
            UPDATE workspace_requests SET request=json_set(request,'$.command.in_reply_to','words','$.command.reply_digest',(SELECT digest FROM workspace_comments WHERE id='words'),'$.command.outcome','handed_over') WHERE key='reply';
            INSERT INTO workspace_message_outcomes(id,thread,source,kind,reference) SELECT 'reply',thread,'words','handed_over','reply' FROM workspace_comments WHERE id='reply';
            INSERT INTO workspace_settings(key,value) VALUES ('stand_in_wakes',40),('stand_in_quiet_minutes',10),('stand_in_unlocked:officer',1),('stand_in_unlocked_at:officer',1);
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
                 UNION ALL SELECT key||value FROM workspace_settings WHERE key IN ('stand_in_wakes','stand_in_quiet_minutes')
                 UNION ALL SELECT document FROM workspace_receivers WHERE session='worker-b'
                 ORDER BY 1",
            )
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    };
    let unlock = || -> (i64, Option<i64>) {
        open()
            .query_row(
                "SELECT value,(SELECT value FROM workspace_settings WHERE key='stand_in_unlocked_at:officer')
                 FROM workspace_settings WHERE key='stand_in_unlocked:officer'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
    };
    let before = stored();
    assert_eq!(before.len(), 9);
    assert_eq!(unlock(), (1, Some(1)));
    w.start();
    assert_eq!(unlock(), (0, None));
    assert_eq!(super::rows(&open(), "workspace_stand_in_wakes"), json!([]));
    let view = w.show();
    let officer = &view["main_brief"]["officer"];
    assert_eq!(officer["latest"]["reply"]["comment"], "reply");
    assert_eq!(officer["latest"]["settled"], true);
    assert!(
        officer["left"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["comment"] != "words")
    );
    let shown = view["grants"].as_array().unwrap().iter();
    let shown: Vec<_> = shown.filter(|g| g["id"] == "officer").collect();
    assert_eq!(shown[0]["capabilities"], json!(["stand_in", "create"]));
    assert!(
        view["message_outcomes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| {
                o["source"] == "words" && o["reference"] == "reply" && o["kind"] == "handed_over"
            })
    );
    let (status, body) = read(&w);
    assert_eq!(status, 403, "{body}");
    assert!(body.contains("serves the session nothing"), "{body}");
    let task = view["journal"]["tasks"][0]["id"].clone();
    for (key, command) in [
        ("b-discuss", discuss),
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

    let company = json!({"kind":"company"});
    let commission = json!({"operation":"commission","role":"main","sessions":["worker-a"],"scope":company,"capabilities":["stand_in","manage"],"source":source,"reason":"Fixture"});
    w.reject("still-main-commission", "commander", commission);
    let nowhere = json!({"kind":"target","key":"task:nowhere"});
    w.reject("lost", "commander", json!({"operation":"grant","session":"worker-a","scope":nowhere,"capabilities":["work"],"source":source,"reason":"Fixture"}));
    w.reject("lost-main", "commander", json!({"operation":"commission","role":"main","sessions":["worker-a"],"scope":nowhere,"capabilities":["work"],"source":source,"reason":"Fixture"}));
    let extra = json!({"operation":"grant","session":"worker-a","scope":company,"capabilities":["stand_in"],"source":source,"reason":"Second locked grant"});
    w.apply("grant-stand-in", "commander", extra);
    w.apply("switch-again", "commander", switch(1));
    w.apply(
        "amended",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"More."}),
    );
    assert_eq!(stored(), before);
    assert_eq!(read(&w).0, 403);
    let mut fresh = switch(2);
    fresh["stand_in_unlock"] = json!("officer");
    w.apply("fresh", "commander", fresh);
    let active = unlock();
    assert_eq!(active.0, 1);
    assert!(active.1.is_some_and(|sequence| sequence > 1));
    w.stop();
    w.start();
    assert_eq!(unlock(), active);
    assert_eq!(read(&w).0, 200);
    let old = super::grokbot_stand_in::digest(&w, "words");
    w.reject(
        "legacy-duplicate",
        "worker-b",
        json!({"operation":"wake","thread":thread,"comment":"words","digest":old}),
    );
    let digest = super::grokbot_stand_in::digest(&w, "amended");
    let wake = json!({"operation":"wake","thread":thread,"comment":"amended","digest":digest});
    let receipt = w.apply("fresh-wake", "worker-b", wake);
    assert_eq!(receipt["result"]["wakes_used"], 1);
    assert_eq!(stored(), before);

    w.apply(
        "revoke",
        "commander",
        json!({"operation":"revoke","grant":"officer","reason":"Fixture"}),
    );
    assert_eq!(unlock(), (0, None));
    assert_eq!(read(&w).0, 200);
    w.reject(
        "wake-revoked",
        "worker-b",
        json!({"operation":"wake","thread":thread,"comment":"words","digest":"x"}),
    );
    let revoked: Option<String> = open()
        .query_row(
            "SELECT revoked_at FROM workspace_grants WHERE id='officer'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(revoked.is_some());
}
