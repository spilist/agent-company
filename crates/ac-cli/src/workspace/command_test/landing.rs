use super::{Workspace, import_records};
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    time::{Duration, Instant},
};

#[test]
fn report_is_landed_and_installed_by_server_clock() {
    let mut w = Workspace::new();
    w.open();
    let records = [
        json!({"type":"session_meta","payload":{"id":"landing-source"}}),
        json!({"type":"response_item","timestamp":"2026-12-05T00:00:00Z","payload":{"type":"message","role":"user","id":"landing-event","content":[{"type":"input_text","text":"Be main"}]}}),
    ];
    let snapshot = import_records(
        &w,
        &w.directory.path().join("landing-source.jsonl"),
        &records,
    );
    let source = json!({"session":"landing-source","event":"landing-event","snapshot":snapshot});
    w.apply("landing-commission", "commander", json!({"operation":"commission","role":"main","sessions":["worker-b"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Fixture main"}));
    w.apply("landing-bind", "worker-b", json!({"operation":"bind","commission":"landing-commission","generation":0,"session":"worker-b","reason":"Fixture","evidence":[{"reference":"fixture","observation":"Main is registered."}]}));
    let state = w.directory.path().join("landing-state");
    let provider = w.directory.path().join("landing-provider");
    let script = format!(
        r##"#!/usr/bin/env python3
import json,pathlib,sys
p=pathlib.Path({state:?})
s=json.loads(p.read_text()) if p.exists() else {{"exists":False,"head":None,"base":None,"tested_head":None,"tested_base":None,"tested_merge":None,"ci":None,"conflict":False,"merged_commit":None,"installed_commit":None}}
r=json.load(sys.stdin); op=r['operation']; head='1'*40; base='2'*40; candidate='3'*40
if op=='observe': print(json.dumps(s)); sys.exit(0)
if op=='open': s.update(exists=True,head=head,base=base,tested_head=head,tested_base=base,tested_merge=candidate,ci='success')
elif op=='merge':
 assert r['expected_head']==head and r['expected_base']==base and r['tested_merge']==candidate
 s['merged_commit']=candidate
elif op=='install':
 assert r['merged_commit']==candidate
 s['installed_commit']=candidate
p.write_text(json.dumps(s)); print('{{"ok":true}}')
"##,
        state = state.to_string_lossy()
    );
    fs::write(&provider, script).unwrap();
    fs::set_permissions(&provider, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(w.directory.path().join("landing-enabled"), "").unwrap();
    w.stop();
    w.start();
    w.apply(
        "landing-pickup",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    w.apply("landing-report","worker-a",json!({"operation":"report","task":"ws-request-task","expected":w.basis(),"sortie":"ws-landing-pickup","summary":"Done","commit":"1".repeat(40),"evidence":[{"reference":"fixture","observation":"Done"}]}));
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        if let Ok(data) = fs::read(&state)
            && let Ok(value) = serde_json::from_slice::<Value>(&data)
            && value["installed_commit"] == "3".repeat(40)
        {
            break;
        }
        assert!(
            Instant::now() < until,
            "server did not land and install the report"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(
        w.show()["journal"]["tasks"][0]["state"]["phase"],
        "reported"
    );
}

#[test]
fn managed_install_runs_upgrade_in_the_exact_merged_checkout() {
    use std::process::Command;
    let mut w = Workspace::new();
    w.open();
    let records = [
        json!({"type":"session_meta","payload":{"id":"install-source"}}),
        json!({"type":"response_item","timestamp":"2026-12-05T00:00:00Z","payload":{"type":"message","role":"user","id":"install-event","content":[{"type":"input_text","text":"Be main"}]}}),
    ];
    let snapshot = import_records(
        &w,
        &w.directory.path().join("install-source.jsonl"),
        &records,
    );
    let source = json!({"session":"install-source","event":"install-event","snapshot":snapshot});
    w.apply("install-commission", "commander", json!({"operation":"commission","role":"main","sessions":["worker-b"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Fixture main"}));
    w.apply("install-bind", "worker-b", json!({"operation":"bind","commission":"install-commission","generation":0,"session":"worker-b","reason":"Fixture","evidence":[{"reference":"fixture","observation":"Registered."}]}));
    let repo = w.directory.path().join("checkout");
    fs::create_dir(&repo).unwrap();
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .args(args)
            .current_dir(&repo)
            .output()
            .unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    git(&["init", "-q"]);
    fs::write(repo.join("input"), "one").unwrap();
    git(&["add", "input"]);
    git(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.test",
        "commit",
        "-qm",
        "one",
    ]);
    let head = git(&["rev-parse", "HEAD"]);
    fs::write(repo.join("input"), "two").unwrap();
    git(&["add", "input"]);
    git(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.test",
        "commit",
        "-qm",
        "two",
    ]);
    let merged = git(&["rev-parse", "HEAD"]);
    let bin = w.directory.path().join("bin");
    fs::create_dir(&bin).unwrap();
    let executable = |path: &std::path::Path, text: &str| {
        fs::write(path, text).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    };
    executable(
        &bin.join("make"),
        &format!(
            "#!/bin/sh\ntest \"$1\" = upgrade || exit 2\ntest \"$AC_SETTINGS\" = '{}' || exit 3\nmkdir -p \"$AC_STORE/runtime/current\"\nprintf '%s' '{}' > \"$AC_STORE/runtime/current/revision\"\n",
            w.directory.path().join("nondefault-settings.env").display(),
            merged
        ),
    );
    executable(
        &w.directory.path().join("fake-systemd-run"),
        "#!/bin/sh\nshift 3\nexport \"${1#--setenv=}\"; export \"${2#--setenv=}\"; export \"${3#--setenv=}\"\nshift 3\nexec \"$@\"\n",
    );
    executable(
        &w.directory.path().join("fake-systemctl"),
        "#!/bin/sh\nprintf 'LoadState=loaded\\nActiveState=active\\nSubState=exited\\nResult=success\\nExecMainStatus=0\\n'\n",
    );
    let state = w.directory.path().join("landing-state");
    let script = format!(
        r##"#!/usr/bin/env python3
import json,pathlib,sys
p=pathlib.Path({state:?}); r=json.load(sys.stdin); op=r['operation']; head={head:?}; merged={merged:?}; checkout={checkout:?}; base='2'*40
s=json.loads(p.read_text()) if p.exists() else {{'exists':False,'head':None,'base':None,'tested_head':None,'tested_base':None,'tested_merge':None,'ci':None,'conflict':False,'merged_commit':None,'installed_commit':None}}
if op=='observe': print(json.dumps(s)); sys.exit(0)
if op=='open': s.update(exists=True,head=head,base=base,tested_head=head,tested_base=base,tested_merge=merged,ci='success')
elif op=='merge':
 assert r['expected_head']==head and r['expected_base']==base and r['tested_merge']==merged
 s['merged_commit']=merged
elif op=='prepare_install':
 assert r['merged_commit']==merged
 s['checkout']=checkout
elif op=='confirm_install':
 assert r['merged_commit']==merged
 s['installed_commit']=merged
else: raise Exception(op)
p.write_text(json.dumps(s)); print('{{"ok":true}}')
"##,
        state = state.to_string_lossy(),
        head = head,
        merged = merged,
        checkout = repo.to_string_lossy()
    );
    executable(&w.directory.path().join("landing-provider"), &script);
    fs::write(w.directory.path().join("landing-enabled"), "").unwrap();
    fs::write(w.directory.path().join("managed-landing"), "").unwrap();
    w.stop();
    w.start();
    w.apply(
        "install-pickup",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    w.apply("install-report","worker-a",json!({"operation":"report","task":"ws-request-task","expected":w.basis(),"sortie":"ws-install-pickup","summary":"Done","commit":head,"evidence":[{"reference":"fixture","observation":"Done"}]}));
    let fence_deadline = Instant::now() + Duration::from_secs(18);
    loop {
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        let fenced = db
            .query_row(
                "SELECT count(*) FROM landing_install_fence WHERE task='ws-request-task'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .unwrap_or(0);
        if fenced == 1 {
            break;
        }
        assert!(
            Instant::now() < fence_deadline,
            "merge fence was not recorded"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    w.reject("cancel-during-install", "commander", json!({"operation":"cancel","task":"ws-request-task","expected":w.basis(),"reason":"Fixture cancellation"}));
    w.reject("revoke-main-during-install", "commander", json!({"operation":"revoke_commission","commission":"install-commission","reason":"Fixture revocation"}));
    let deadline = Instant::now() + Duration::from_secs(45);
    loop {
        if let Ok(data) = fs::read(&state)
            && let Ok(value) = serde_json::from_slice::<Value>(&data)
            && value["installed_commit"] == merged
            && !w.store.join("landing-install.json").exists()
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "managed installer did not confirm installation; state={:?}, reservation={:?}",
            fs::read_to_string(&state),
            fs::read_to_string(w.store.join("landing-install.json"))
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(
        fs::read_to_string(w.store.join("runtime/current/revision")).unwrap(),
        merged
    );
    assert!(!w.store.join("landing-install.json").exists());
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        let fenced: i64 = db
            .query_row("SELECT count(*) FROM landing_install_fence", [], |r| {
                r.get(0)
            })
            .unwrap();
        if fenced == 0 {
            break;
        }
        assert!(Instant::now() < until, "install fence was not released");
        std::thread::sleep(Duration::from_millis(50));
    }
    w.apply("revoke-main-after-install", "commander", json!({"operation":"revoke_commission","commission":"install-commission","reason":"Fixture revocation after completion"}));
}

#[test]
fn cancelled_premerge_report_releases_lane_for_next_report() {
    let mut w = Workspace::new();
    w.open();
    let records = [
        json!({"type":"session_meta","payload":{"id":"cancel-source"}}),
        json!({"type":"response_item","timestamp":"2026-12-05T00:00:00Z","payload":{"type":"message","role":"user","id":"cancel-event","content":[{"type":"input_text","text":"Be main"}]}}),
    ];
    let snapshot = import_records(
        &w,
        &w.directory.path().join("cancel-source.jsonl"),
        &records,
    );
    let source = json!({"session":"cancel-source","event":"cancel-event","snapshot":snapshot});
    w.apply("cancel-commission","commander",json!({"operation":"commission","role":"main","sessions":["worker-b"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Fixture"}));
    w.apply("cancel-bind","worker-b",json!({"operation":"bind","commission":"cancel-commission","generation":0,"session":"worker-b","reason":"Fixture","evidence":[{"reference":"fixture","observation":"Registered"}]}));
    let provider = w.directory.path().join("landing-provider");
    let seen = w.directory.path().join("seen");
    let script = format!(
        r##"#!/usr/bin/env python3
import json,pathlib,sys
r=json.load(sys.stdin); task=r['work']['task']; op=r['operation']; h='1'*40; b='2'*40; m='3'*40
if op=='observe':
 pathlib.Path({seen:?}).write_text(task)
 print(json.dumps({{'exists':True,'head':h,'base':b,'tested_head':h,'tested_base':b,'tested_merge':m,'ci':'pending','conflict':False,'merged_commit':None,'installed_commit':None}})); sys.exit(0)
pathlib.Path({seen:?}).write_text(task); print('{{"ok":true}}')
"##,
        seen = seen.to_string_lossy()
    );
    fs::write(&provider, script).unwrap();
    fs::set_permissions(&provider, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(w.directory.path().join("landing-enabled"), "").unwrap();
    w.stop();
    w.start();
    w.apply(
        "cancel-pickup",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    w.apply("cancel-report","worker-a",json!({"operation":"report","task":"ws-request-task","expected":w.basis(),"sortie":"ws-cancel-pickup","summary":"Done","commit":"1".repeat(40),"evidence":[{"reference":"fixture","observation":"Done"}]}));
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        let active=db.query_row("SELECT count(*) FROM landing_progress WHERE status='active' AND task='ws-request-task'",[],|r|r.get::<_,i64>(0)).unwrap_or(0);
        if active == 1 {
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(50));
    }
    w.apply("cancel-first","commander",json!({"operation":"cancel","task":"ws-request-task","expected":w.basis(),"reason":"Fixture"}));
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        let active = db
            .query_row(
                "SELECT count(*) FROM landing_progress WHERE status='active'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .unwrap();
        if active == 0 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "cancelled task wedged landing lane"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    w.apply("next", "commander", json!({"operation":"open","title":"Next","body":"Next task","requirements":"Land next","session":"worker-a","consumer":"commander"}));
    let expected = || {
        let view = w.show();
        view["threads"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == "ws-next-task")
            .unwrap()["basis"]["task"]["expected"]
            .clone()
    };
    w.apply(
        "next-pickup",
        "worker-a",
        json!({"operation":"take","task":"ws-next-task","expected":expected()}),
    );
    w.apply("next-report", "worker-a", json!({"operation":"report","task":"ws-next-task","expected":expected(),"sortie":"ws-next-pickup","summary":"Done","commit":"1".repeat(40),"evidence":[{"reference":"fixture","observation":"Done"}]}));
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if fs::read_to_string(&seen).ok().as_deref() == Some("ws-next-task") {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "following report was never observed"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn queue_fixture(lost: bool) {
    let mut w = Workspace::new();
    w.open();
    let records = [
        json!({"type":"session_meta","payload":{"id":"queue-source"}}),
        json!({"type":"response_item","timestamp":"2026-12-05T00:00:00Z","payload":{"type":"message","role":"user","id":"queue-event","content":[{"type":"input_text","text":"Be main"}]}}),
    ];
    let snapshot = import_records(&w, &w.directory.path().join("queue-source.jsonl"), &records);
    let source = json!({"session":"queue-source","event":"queue-event","snapshot":snapshot});
    w.apply("queue-commission","commander",json!({"operation":"commission","role":"main","sessions":["worker-b"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Fixture"}));
    w.apply("queue-bind","worker-b",json!({"operation":"bind","commission":"queue-commission","generation":0,"session":"worker-b","reason":"Fixture","evidence":[{"reference":"fixture","observation":"Registered"}]}));
    let state = w.directory.path().join("queue-state");
    let count = w.directory.path().join("queue-count");
    let script = format!(
        r##"#!/usr/bin/env python3
import json,pathlib,sys
p=pathlib.Path({state:?}); count=pathlib.Path({count:?}); r=json.load(sys.stdin); op=r['operation']; head='1'*40; merged='3'*40
s=json.loads(p.read_text()) if p.exists() else {{'mode':'queue','exists':False,'head':None,'base':None,'tested_head':None,'tested_base':None,'tested_merge':None,'ci':None,'conflict':False,'merged_commit':None,'installed_commit':None,'queue_policy_verified':True,'queue_state':None,'merged_commit_checks_verified':False}}
if op=='observe': print(json.dumps(s)); sys.exit(0)
if op=='open': s.update(exists=True,head=head,queue_state='unqueued')
elif op=='enqueue':
 assert r['expected_head']==head
 count.write_text(str(int(count.read_text())+1) if count.exists() else '1')
 if {lost}: sys.exit(1)
 s.update(queue_state='merged',merged_commit=merged,merged_commit_checks_verified=True)
elif op=='install':
 assert r['merged_commit']==merged
 s['installed_commit']=merged
else: raise Exception(op)
p.write_text(json.dumps(s)); print('{{"ok":true}}')
"##,
        state = state.to_string_lossy(),
        count = count.to_string_lossy(),
        lost = if lost { "True" } else { "False" }
    );
    let provider = w.directory.path().join("landing-provider");
    fs::write(&provider, script).unwrap();
    fs::set_permissions(&provider, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(w.directory.path().join("landing-enabled"), "").unwrap();
    w.stop();
    w.start();
    w.apply(
        "queue-pickup",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    w.apply("queue-report","worker-a",json!({"operation":"report","task":"ws-request-task","expected":w.basis(),"sortie":"ws-queue-pickup","summary":"Done","commit":"1".repeat(40),"evidence":[{"reference":"fixture","observation":"Done"}]}));
    let deadline = Instant::now() + Duration::from_secs(24);
    loop {
        let finished = if lost {
            count.exists()
        } else {
            fs::read(&state)
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .is_some_and(|v| v["installed_commit"] == "3".repeat(40))
        };
        if finished {
            break;
        }
        assert!(Instant::now() < deadline, "queue flow did not progress");
        std::thread::sleep(Duration::from_millis(50));
    }
    if lost {
        w.reject("queue-cancel", "commander", json!({"operation":"cancel","task":"ws-request-task","expected":w.basis(),"reason":"Fixture"}));
        w.stop();
        w.start();
        std::thread::sleep(Duration::from_secs(5));
        assert_eq!(
            fs::read_to_string(count).unwrap(),
            "1",
            "unknown enqueue outcome must never be blindly replayed"
        );
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM landing_install_fence WHERE task='ws-request-task'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            1
        );
    }
}

#[test]
fn queue_merged_revision_is_installed_after_verified_checks() {
    queue_fixture(false);
}

#[test]
fn uncertain_enqueue_keeps_fence_and_is_not_repeated_after_restart() {
    queue_fixture(true);
}

#[test]
fn observation_does_not_hold_writer_and_stale_result_causes_no_effect() {
    let mut w = Workspace::new();
    w.open();
    let records = [
        json!({"type":"session_meta","payload":{"id":"stale-source"}}),
        json!({"type":"response_item","timestamp":"2026-12-05T00:00:00Z","payload":{"type":"message","role":"user","id":"stale-event","content":[{"type":"input_text","text":"Be main"}]}}),
    ];
    let snapshot = import_records(&w, &w.directory.path().join("stale-source.jsonl"), &records);
    let source = json!({"session":"stale-source","event":"stale-event","snapshot":snapshot});
    w.apply("stale-commission","commander",json!({"operation":"commission","role":"main","sessions":["worker-b"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Fixture"}));
    w.apply("stale-bind","worker-b",json!({"operation":"bind","commission":"stale-commission","generation":0,"session":"worker-b","reason":"Fixture","evidence":[{"reference":"fixture","observation":"Registered"}]}));
    let entered = w.directory.path().join("observing");
    let effect = w.directory.path().join("effect");
    let provider = w.directory.path().join("landing-provider");
    let script = format!(
        r##"#!/usr/bin/env python3
import json,pathlib,sys,time
r=json.load(sys.stdin)
if r['operation']=='observe':
 pathlib.Path({entered:?}).touch(); time.sleep(2)
 print(json.dumps({{'exists':False,'head':None,'base':None,'tested_head':None,'tested_base':None,'tested_merge':None,'ci':None,'conflict':False,'merged_commit':None,'installed_commit':None}}))
else: pathlib.Path({effect:?}).touch(); print('{{"ok":true}}')
"##,
        entered = entered.to_string_lossy(),
        effect = effect.to_string_lossy()
    );
    fs::write(&provider, script).unwrap();
    fs::set_permissions(&provider, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(w.directory.path().join("landing-enabled"), "").unwrap();
    w.stop();
    w.start();
    w.apply(
        "stale-pickup",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    w.apply("stale-report","worker-a",json!({"operation":"report","task":"ws-request-task","expected":w.basis(),"sortie":"ws-stale-pickup","summary":"Done","commit":"1".repeat(40),"evidence":[{"reference":"fixture","observation":"Done"}]}));
    let deadline = Instant::now() + Duration::from_secs(10);
    while !entered.exists() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(30));
    }
    let now = Instant::now();
    w.apply("stale-cancel","commander",json!({"operation":"cancel","task":"ws-request-task","expected":w.basis(),"reason":"Fixture"}));
    assert!(
        now.elapsed() < Duration::from_secs(2),
        "observation held the writer"
    );
    std::thread::sleep(Duration::from_secs(3));
    assert!(
        !effect.exists(),
        "stale observation caused an external action"
    );
}
