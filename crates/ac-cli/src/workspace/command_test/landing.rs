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
        if let Ok(data) = fs::read(&state) {
            if let Ok(value) = serde_json::from_slice::<Value>(&data) {
                if value["installed_commit"] == "3".repeat(40) {
                    break;
                }
            }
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
            "#!/bin/sh\ntest \"$1\" = upgrade || exit 2\nmkdir -p \"$AC_STORE/runtime/current\"\nprintf '%s' '{}' > \"$AC_STORE/runtime/current/revision\"\n",
            merged
        ),
    );
    executable(
        &w.directory.path().join("fake-systemd-run"),
        "#!/bin/sh\nshift 4\nexec \"$@\"\n",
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
if op=='open': s.update(exists=True,head=head,base=base,tested_head=head,tested_base=base,tested_merge=merged,ci='success',checkout=checkout)
elif op=='merge':
 assert r['expected_head']==head and r['expected_base']==base and r['tested_merge']==merged
 s['merged_commit']=merged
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
    let deadline = Instant::now() + Duration::from_secs(25);
    loop {
        if let Ok(data) = fs::read(&state) {
            if let Ok(value) = serde_json::from_slice::<Value>(&data) {
                if value["installed_commit"] == merged {
                    break;
                }
            }
        }
        assert!(
            Instant::now() < deadline,
            "managed installer did not confirm installation"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(
        fs::read_to_string(w.store.join("runtime/current/revision")).unwrap(),
        merged
    );
    assert!(!w.store.join("landing-install.json").exists());
}
