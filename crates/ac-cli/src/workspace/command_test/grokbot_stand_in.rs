use super::*;

pub(super) const GROK: &str = "grok-bot-remote";

fn register_grok(w: &Workspace) {
    w.apply(
        "register-grok",
        "commander",
        json!({"operation":"register","session":GROK,"engine":"grok","provider_session":"grok-bot-remote-mcp-fixture","label":"Grok Bot"}),
    );
    w.issue_key(GROK);
}

pub(super) fn seat_version(w: &Workspace) -> u64 {
    rusqlite::Connection::open(w.store.join("journal.sqlite3"))
        .unwrap()
        .query_row(
            "SELECT CAST(value AS INTEGER) FROM workspace_settings WHERE key='seat_loop_version'",
            [],
            |r| r.get::<_, i64>(0),
        )
        .map(|v| v.max(0) as u64)
        .unwrap_or(0)
}

pub(super) fn seat_loop(w: &Workspace, key: &str, fields: Value) {
    let mut command = json!({"operation":"seat_loop","enabled":false,"skip":[],"reason":"Disposable stand-in trial","expected":seat_version(w)});
    if let Some(object) = fields.as_object() {
        for (name, value) in object {
            command[name] = value.clone();
        }
    }
    w.apply(key, "commander", command);
}

pub(super) fn unlock(w: &Workspace, key: &str, wakes: u64, quiet: u64, grant: &str) {
    w.apply(
        key,
        "commander",
        json!({"operation":"seat_loop","enabled":false,"skip":[],"reason":"Disposable stand-in trial","expected":seat_version(w),
            "stand_in_wakes":wakes,"stand_in_quiet_minutes":quiet,"stand_in_unlock":grant}),
    );
}

fn main_thread(w: &Workspace) -> String {
    w.apply(
        "stand-in-thread",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Work for the stand-in trial","session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned()
}

pub(super) fn digest(w: &Workspace, comment: &str) -> String {
    let view = w.show();
    let row = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == comment)
        .unwrap();
    row["amended"]["digest"]
        .as_str()
        .or_else(|| row["source"]["snapshot"].as_str())
        .unwrap()
        .to_owned()
}

fn officer(w: &Workspace) -> Value {
    w.show()["main_brief"]["officer"].clone()
}

pub(super) fn former_main_vacated(w: &Workspace, source: &Value) {
    w.apply(
        "commission-main",
        "commander",
        json!({"operation":"commission","role":"main","sessions":["worker-b"],"scope":{"kind":"company"},
            "capabilities":["create","work","manage","assess","publish"],"source":source,"reason":"Former main fixture"}),
    );
    w.apply(
        "bind-main",
        "worker-b",
        json!({"operation":"bind","commission":"commission-main","generation":0,"session":"worker-b",
            "reason":"Retire to vacant","evidence":[{"reference":"fixture","observation":"Registered session"}]}),
    );
    w.apply(
        "vacate-main",
        "commander",
        json!({"operation":"revoke_commission","commission":"commission-main","reason":"No main for the trial"}),
    );
}

pub(super) fn trial(w: &mut Workspace, wakes: u64, quiet: u64) -> (String, Value, String) {
    w.open();
    let source = w.show()["comments"][0]["source"].clone();
    register_grok(w);
    former_main_vacated(w, &source);
    w.apply(
        "grant-officer",
        "commander",
        json!({"operation":"grant","session":GROK,"scope":{"kind":"company"},
            "capabilities":["stand_in","create","work","manage","assess","publish"],"source":source,"reason":"Stand-in trial"}),
    );
    unlock(w, "unlock-officer", wakes, quiet, "grant-officer");
    let thread = main_thread(w);
    w.apply(
        "words",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"Please make the disposable change and bring me the result."}),
    );
    let text = digest(w, "words");
    (thread, source, text)
}

#[test]
fn a_locked_stand_in_is_refused_and_unlocking_is_commander_only_and_cleared_by_main() {
    let w = Workspace::new();
    w.open();
    register_grok(&w);
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        "grant-officer",
        "commander",
        json!({"operation":"grant","session":GROK,"scope":{"kind":"company"},
            "capabilities":["stand_in","create","work","manage","assess","publish"],"source":source,"reason":"Stand-in trial"}),
    );
    assert_eq!(w.get(GROK, "state?select=true", &[]).status().as_u16(), 403);
    let out = w
        .command(
            "wake-locked",
            GROK,
            json!({"operation":"wake","thread":"ws-request-task","comment":"request","digest":"x"}),
        )
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("serves the session nothing"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    for (key, command) in [
        (
            "grant-by-stand-in",
            json!({"operation":"grant","session":"worker-a","scope":{"kind":"company"},"capabilities":["stand_in"],"source":source,"reason":"No."}),
        ),
        (
            "seed-by-stand-in",
            json!({"operation":"seat_loop","enabled":true,"skip":[],"reason":"No.","expected":0}),
        ),
    ] {
        w.reject(key, GROK, command);
    }
    seat_loop(&w, "lock-commander", json!({}));
    w.reject(
        "grant-scoped",
        "commander",
        json!({"operation":"grant","session":GROK,"scope":{"kind":"target","key":"task:ws-request-task"},
            "capabilities":["stand_in"],"source":source,"reason":"Scoped stand-in must fail"}),
    );
    assert_eq!(w.get(GROK, "state?select=true", &[]).status().as_u16(), 403);
    unlock(&w, "unlock", 4, 0, "grant-officer");
    assert_eq!(w.get(GROK, "state?select=true", &[]).status().as_u16(), 200);
    assert_eq!(
        w.get("worker-a", "state?select=true", &[])
            .status()
            .as_u16(),
        200
    );
    w.apply(
        "register-grok-2",
        "commander",
        json!({"operation":"register","session":"grok-bot-remote-2","engine":"grok","provider_session":"grok-bot-remote-2","label":"Grok Bot 2"}),
    );
    w.issue_key("grok-bot-remote-2");
    w.apply(
        "grant-officer-2",
        "commander",
        json!({"operation":"grant","session":"grok-bot-remote-2","scope":{"kind":"company"},"capabilities":["stand_in"],"source":source,"reason":"Second"}),
    );
    w.reject(
        "unlock-two",
        "commander",
        json!({"operation":"seat_loop","enabled":false,"skip":[],"reason":"Second","expected":seat_version(&w),
            "stand_in_unlock":"grant-officer-2"}),
    );
    for (key, command) in [
        (
            "grant-commander-only",
            json!({"operation":"grant","session":"worker-a","scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"No."}),
        ),
        (
            "commission-commander-only",
            json!({"operation":"commission","role":"main","sessions":["worker-a"],"scope":{"kind":"company"},"capabilities":["create"],"source":source,"reason":"No."}),
        ),
        (
            "wip-commander-only",
            json!({"operation":"wip","limit":3,"reason":"No."}),
        ),
        (
            "retro-commander-only",
            json!({"operation":"retro","hour":0,"minute":0,"period_hours":24,"reason":"No."}),
        ),
        (
            "seat-commander-only",
            json!({"operation":"seat_loop","enabled":false,"skip":[],"reason":"No.","expected":seat_version(&w)}),
        ),
    ] {
        w.reject(key, GROK, command);
    }
    former_main_vacated(&w, &source);
    assert_eq!(w.get(GROK, "state?select=true", &[]).status().as_u16(), 403);
    unlock(&w, "again-unlock", 4, 0, "grant-officer");
    assert_eq!(w.get(GROK, "state?select=true", &[]).status().as_u16(), 200);
    w.apply(
        "revoke",
        "commander",
        json!({"operation":"revoke","grant":"grant-officer","reason":"End trial"}),
    );
    assert_eq!(w.get(GROK, "state?select=true", &[]).status().as_u16(), 200);
    w.reject(
        "wake-after-revoke",
        GROK,
        json!({"operation":"wake","thread":"ws-request-task","comment":"request","digest":"x"}),
    );
}

#[path = "grokbot_handover.rs"]
mod handover;

#[test]
fn wake_limits_quiet_time_and_exhaustion_hold_on_a_disposable_store() {
    let mut w = Workspace::new();
    let (thread, _source, text) = trial(&mut w, 1, 0);
    w.apply(
        "wake-one",
        GROK,
        json!({"operation":"wake","thread":thread,"comment":"words","digest":text}),
    );
    w.apply(
        "second-word",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"Second request."}),
    );
    let second = digest(&w, "second-word");
    w.reject(
        "wake-two",
        GROK,
        json!({"operation":"wake","thread":thread,"comment":"second-word","digest":second}),
    );
    w.apply(
        "revoke-for-reset",
        "commander",
        json!({"operation":"revoke","grant":"grant-officer","reason":"Reset fixture"}),
    );
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        "grant-again",
        "commander",
        json!({"operation":"grant","session":GROK,"scope":{"kind":"company"},
            "capabilities":["stand_in","create","work","manage","assess","publish"],"source":source,"reason":"Second trial"}),
    );
    unlock(&w, "unlock-quiet", 5, 10, "grant-again");
    w.apply(
        "wake-one-quiet",
        GROK,
        json!({"operation":"wake","thread":thread,"comment":"second-word","digest":second}),
    );
    assert_eq!(officer(&w)["state"], "vacant");
    w.apply(
        "third-word",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"Third request."}),
    );
    let third_digest = digest(&w, "third-word");
    w.reject(
        "wake-quiet",
        GROK,
        json!({"operation":"wake","thread":thread,"comment":"third-word","digest":third_digest}),
    );
}

#[test]
fn a_stand_in_recognizes_a_commander_choice_without_main_and_keeps_it_distinct() {
    let mut w = Workspace::new();
    let (thread, _source, _text) = trial(&mut w, 4, 0);
    let basis = crate::conversation::thread(&w, &thread)["basis"].clone();
    w.apply(
        "ask-choice",
        GROK,
        json!({"operation":"question","thread":thread,"basis":basis,
            "body":"Which disposable option should I use?","options":["alpha","beta"],
            "respondent":"commander","affects":[],"supersedes":null}),
    );
    w.apply(
        "commander-choice",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"alpha"}),
    );
    let text = digest(&w, "commander-choice");
    let basis = crate::conversation::thread(&w, &thread)["basis"].clone();
    w.apply(
        "recognize",
        GROK,
        json!({"operation":"recognize_answer","thread":thread,"question":"ask-choice",
            "basis":basis,"comment":"commander-choice","digest":text,"choice":"alpha",
            "rationale":null,"reviewed":null}),
    );
    let view = w.show();
    let q = view["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == "ask-choice")
        .unwrap();
    assert_eq!(q["state"], "answered");
    assert_eq!(q["recognition"]["actor"], GROK);
    assert_eq!(q["recognition"]["choice"], "alpha");
}

#[test]
fn a_relayed_quote_carries_its_origin_and_never_authorizes_a_commander_choice() {
    let mut w = Workspace::new();
    let (thread, _source, _text) = trial(&mut w, 4, 0);
    let quote = format!(
        "{}\n{}\n\nPlease change the disposable file from the quoted words.",
        "Unverified user quote relayed by a session",
        json!({"conversation":"fixture-disposable-conversation","event":"q1","revision":"1","role":"user"})
    );
    w.apply(
        "relay-quote",
        GROK,
        json!({"operation":"comment","thread":thread,"request_reply":true,"body":quote}),
    );
    let quote_digest = digest(&w, "relay-quote");
    let woken = w.apply(
        "wake-quote",
        GROK,
        json!({"operation":"wake","thread":thread,"comment":"relay-quote","digest":quote_digest}),
    );
    assert_eq!(woken["result"]["origin"], "unverified_quote");
    let origin: String = rusqlite::Connection::open(w.store.join("journal.sqlite3"))
        .unwrap()
        .query_row(
            "SELECT origin FROM workspace_stand_in_wakes WHERE comment='relay-quote'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(origin, "unverified_quote");
    let basis = crate::conversation::thread(&w, &thread)["basis"].clone();
    w.apply(
        "quote-work",
        GROK,
        json!({"operation":"work","thread":thread,"basis":basis,
            "mission":"ws-request-mission","mission_revision":1,
            "title":"Quoted disposable change","requirements":"1. Counterexample: Nothing changes.\n2. The file changes.",
            "consumer":"worker-b","session":"worker-a","in_reply_to":"relay-quote","wake_key":"wake-quote"}),
    );
    w.apply(
        "quote-handover",
        GROK,
        json!({"operation":"comment","thread":thread,"body":"Handled the quoted request.","in_reply_to":"relay-quote","reply_digest":quote_digest,"wake_key":"wake-quote","outcome":"handed_over"}),
    );
    let view = w.show();
    let current = &view["main_brief"]["officer"];
    assert_eq!(current["latest"]["settled"], true);
    assert_eq!(current["latest"]["reply"]["actor"], GROK);
    assert!(
        current["left"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["comment"] != "relay-quote")
    );
    w.reject(
        "quote-commander-only",
        GROK,
        json!({"operation":"wip","limit":3,"reason":"Quoted words cannot grant commander authority."}),
    );
}

#[test]
fn a_target_scoped_or_mismatched_stand_in_grant_cannot_be_unlocked() {
    let mut w = Workspace::new();
    let (_thread, _source, _text) = trial(&mut w, 4, 0);
    seat_loop(&w, "lock-invalid", json!({"stand_in_lock":"grant-officer"}));
    let path = w.store.join("journal.sqlite3");
    let db = rusqlite::Connection::open(path).unwrap();
    db.execute(
        "UPDATE workspace_grants SET document=json_set(document,'$.scope',json('{\"kind\":\"target\",\"key\":\"main\"}')) WHERE id='grant-officer'",
        [],
    )
    .unwrap();
    drop(db);
    w.reject(
        "unlock-target-scope",
        "commander",
        json!({"operation":"seat_loop","enabled":false,"skip":[],"reason":"Invalid scope",
            "expected":seat_version(&w),"stand_in_unlock":"grant-officer"}),
    );
    assert_eq!(w.get(GROK, "state?select=true", &[]).status().as_u16(), 403);

    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_grants SET document=json_set(document,'$.scope',json('{\"kind\":\"company\"}'),'$.session','worker-b') WHERE id='grant-officer'",
        [],
    )
    .unwrap();
    drop(db);
    w.reject(
        "unlock-mismatched-session",
        "commander",
        json!({"operation":"seat_loop","enabled":false,"skip":[],"reason":"Mismatched session",
            "expected":seat_version(&w),"stand_in_unlock":"grant-officer"}),
    );
    assert_eq!(w.get(GROK, "state?select=true", &[]).status().as_u16(), 403);
}

#[test]
fn an_answer_outside_officer_tenure_does_not_spend_the_commander_input() {
    let mut w = Workspace::new();
    let (thread, _source, text) = trial(&mut w, 4, 0);
    seat_loop(
        &w,
        "lock-for-answer",
        json!({"stand_in_lock":"grant-officer"}),
    );
    w.apply(
        "former-main-answer",
        "worker-b",
        json!({"operation":"comment","thread":thread,"body":"A former main answers while no officer is active.",
            "in_reply_to":"words"}),
    );
    unlock(&w, "unlock-after-answer", 4, 0, "grant-officer");
    let woken = w.apply(
        "wake-after-answer",
        GROK,
        json!({"operation":"wake","thread":thread,"comment":"words","digest":text}),
    );
    assert_eq!(woken["result"]["state"], "claimed");
}

#[test]
fn a_new_tenure_can_only_deliver_the_existing_task_with_its_opening_wake() {
    let mut w = Workspace::new();
    let (thread, source, text) = trial(&mut w, 4, 0);
    w.apply(
        "wake-1",
        GROK,
        json!({"operation":"wake","thread":thread,"comment":"words","digest":text}),
    );
    let basis = crate::conversation::thread(&w, &thread)["basis"].clone();
    let work = json!({"operation":"work","thread":thread,"basis":basis,
        "mission":"ws-request-mission","mission_revision":1,
        "title":"First task","requirements":"1. Counterexample: Nothing changes.\n2. The file changes.",
        "consumer":"worker-b","session":"worker-a","in_reply_to":"words","wake_key":"wake-1"});
    let task = w.apply("work-open", GROK, work)["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply(
        "revoke",
        "commander",
        json!({"operation":"revoke","grant":"grant-officer","reason":"New tenure"}),
    );
    w.apply(
        "grant-renew",
        "commander",
        json!({"operation":"grant","session":GROK,"scope":{"kind":"company"},
            "capabilities":["stand_in","create","work","manage","assess","publish"],"source":source,"reason":"New tenure"}),
    );
    unlock(&w, "unlock-renew", 4, 0, "grant-renew");
    w.reject(
        "wake-again",
        GROK,
        json!({"operation":"wake","thread":thread,"comment":"words","digest":text}),
    );
    let view = w.show();
    let tasks = view["journal"]["tasks"].as_array().unwrap();
    assert_eq!(tasks.iter().filter(|t| t["id"] == task).count(), 1);
    let reply = |wake: &str| {
        json!({"operation":"comment","thread":thread,"body":"The first task is still the result.",
        "in_reply_to":"words","reply_digest":text,"wake_key":wake,"outcome":"handed_over"})
    };
    w.reject("unrelated-handover", GROK, reply("other-wake"));
    let handed = w.apply("handover-after-tenure", GROK, reply("wake-1"));
    assert_eq!(handed["result"]["origin"], "commander");
    let view = w.show();
    assert_eq!(view["main_brief"]["officer"]["latest"]["settled"], true);
    assert_eq!(
        view["main_brief"]["officer"]["latest"]["reply"]["actor"],
        GROK
    );
}
