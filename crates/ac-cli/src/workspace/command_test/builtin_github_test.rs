use super::{
    Workspace,
    delivery::{
        Overlord, pane, until,
        worker_helpers::{assert_worker_taken, worker_entry, worker_record},
    },
    import_records,
};
use serde_json::json;
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

fn run(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().into()
}

fn assert_request_phase(w: &Workspace) -> serde_json::Value {
    let view = w.show();
    let tasks = view["journal"]["tasks"].as_array().unwrap();
    assert_eq!(
        tasks.iter().find(|t| t["id"] == "ws-request-task").unwrap()["state"]["phase"],
        "reported"
    );
    view
}

fn executable(path: &Path, text: &str) {
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

fn builtin_provider_flow(mode: u8) {
    let mut w = Workspace::new();
    w.open();
    let records = [
        json!({"type":"session_meta","payload":{"id":"builtin-source"}}),
        json!({"type":"response_item","timestamp":"2026-12-05T00:00:00Z","payload":{"type":"message","role":"user","id":"builtin-event","content":[{"type":"input_text","text":"Be main"}]}}),
    ];
    let snapshot = import_records(
        &w,
        &w.directory.path().join("builtin-source.jsonl"),
        &records,
    );
    let source = json!({"session":"builtin-source","event":"builtin-event","snapshot":snapshot});
    w.apply("builtin-commission","commander",json!({"operation":"commission","role":"main","sessions":["worker-b"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Fixture"}));
    w.apply("builtin-bind","worker-b",json!({"operation":"bind","commission":"builtin-commission","generation":0,"session":"worker-b","reason":"Fixture","evidence":[{"reference":"fixture","observation":"Registered"}]}));
    if mode == 0 {
        w.apply("foreign-repo", "commander", json!({"operation":"repository","slug":"foreign","remote":"https://github.com/other/repo.git","reason":"Fixture"}));
        w.apply("foreign", "commander", json!({"operation":"open","title":"Foreign","body":"Other repository","requirements":"Other work","session":"worker-a","consumer":"commander","repository":"foreign"}));
        let expected = || w.basis_for("ws-foreign-task");
        w.apply(
            "foreign-pickup",
            "worker-a",
            json!({"operation":"take","task":"ws-foreign-task","expected":expected()}),
        );
        w.apply("foreign-report", "worker-a", json!({"operation":"report","task":"ws-foreign-task","expected":expected(),"sortie":"ws-foreign-pickup","summary":"Foreign","commit":"f".repeat(40),"evidence":[{"reference":"fixture","observation":"Done"}]}));
    }
    let root = w.directory.path().to_path_buf();
    let repo = root.join("builtin-checkout");
    fs::create_dir(&repo).unwrap();
    run(&repo, &["init", "-q"]);
    run(&repo, &["branch", "-M", "main"]);
    let commit = |value: &str| {
        fs::write(repo.join("input"), value).unwrap();
        run(&repo, &["add", "input"]);
        run(
            &repo,
            &[
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.test",
                "commit",
                "-qm",
                value,
            ],
        );
        run(&repo, &["rev-parse", "HEAD"])
    };
    let base = commit("base");
    let head = commit("head");
    let updated = commit("updated");
    let changed = commit("changed");
    let updated_again = commit("updated-again");
    let merged = commit("merged");
    let bare = root.join("remote.git");
    let out = Command::new("git")
        .args(["clone", "-q", "--bare"])
        .arg(&repo)
        .arg(&bare)
        .output()
        .unwrap();
    assert!(out.status.success());
    run(&bare, &["update-ref", "refs/heads/main", &base]);
    run(&repo, &["checkout", "-q", "--detach", &head]);
    run(
        &repo,
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/owner/repo.git",
        ],
    );
    let bin = root.join("builtin-bin");
    fs::create_dir(&bin).unwrap();
    let real_git = String::from_utf8(Command::new("which").arg("git").output().unwrap().stdout)
        .unwrap()
        .trim()
        .to_owned();
    executable(
        &bin.join("git"),
        &format!(
            r##"#!/usr/bin/env python3
import os,sys
a=sys.argv[1:]; real={real_git:?}; bare={bare:?}
if a[:2]==['remote','get-url']: print('https://github.com/owner/repo.git'); sys.exit(0)
if a[:2]==['ls-remote','--heads']: a[2]=bare
elif 'push' in a:
 i=a.index('origin'); a[i]=bare
elif a[:3]==['fetch','--no-tags','origin']: a[2]=bare
os.execv(real,[real]+a)
"##,
            bare = bare.to_string_lossy()
        ),
    );
    let state = root.join("builtin-state.json");
    let count = root.join("builtin-merge-count");
    let trace = root.join("builtin-gh-trace");
    executable(
        &bin.join("gh"),
        &format!(
            r##"#!/usr/bin/env python3
import json,pathlib,subprocess,sys
p=pathlib.Path({state:?}); counter=pathlib.Path({count:?}); trace=pathlib.Path({trace:?}); bare={bare:?}; git={real_git:?}
head={head:?}; updated={updated:?}; changed={changed:?}; updated_again={updated_again:?}; base={base:?}; merged={merged:?}; mode={mode}
s=json.loads(p.read_text()) if p.exists() else {{'pr':False,'merged':False,'branch':None,'head':head,'runs':0,'changed':False,'rerun':False,'reruns':0,'merge_rejected':False}}
args=sys.argv[1:]
with trace.open('a') as f: f.write(json.dumps(args)+'\n')
def save(): p.write_text(json.dumps(s))
def pull():
 return {{'number':1,'node_id':'PR_1','state':'closed' if s['merged'] else 'open','merged':s['merged'],'merged_at':'2026-01-01T00:00:00Z' if s['merged'] else None,'merge_commit_sha':merged if s['merged'] else None,'mergeable':mode!=5,'mergeable_state':'clean','head':{{'ref':s['branch'],'sha':s['head'],'repo':{{'full_name':'owner/repo'}}}},'base':{{'ref':'main','sha':merged if s['merged'] else base,'repo':{{'full_name':'owner/repo'}}}}}}
if args[:2]==['run','list']:
 assert '--repo' in args and args[args.index('--repo')+1]=='owner/repo'
 if '--branch' in args:
  assert args[args.index('--branch')+1]=='main'
  conclusion_main='failure' if mode==4 else 'success'
  result=[{{'headSha':base,'status':'completed','conclusion':conclusion_main,'databaseId':999}}]
 else:
  assert '--commit' in args and args[args.index('--commit')+1]==s['head']
  s['runs']+=1
  tested=s['head']
  if mode==2 and not s['changed']:
   s.update(head=changed,changed=True); save()
  else: save()
  if mode==3 and s.get('rerun'): conclusion='success'
  elif mode==1: conclusion='failure'
  elif mode==3: conclusion='cancelled'
  else: conclusion='success'
  result=[{{'headSha':head,'status':'completed','conclusion':'success','databaseId':10,'workflowDatabaseId':1}},{{'headSha':tested,'status':'completed','conclusion':conclusion,'databaseId':20,'workflowDatabaseId':1}}]
elif args[:2]==['run','view']:
 run_id=args[2]
 if run_id=='999': result={{'jobs':[]}}
 elif mode==1: result={{'jobs':[{{'name':'run tests','conclusion':'failure'}}]}}
 elif mode==3: result={{'jobs':[{{'name':'runner','conclusion':'failure'}}]}}
 else: result={{'jobs':[]}}
elif args[:2]==['run','rerun']:
 assert '--failed' in args
 s['reruns']+=1; s['rerun']=True; save(); result={{}}
else:
 method=args[args.index('--method')+1]; path=args[args.index('--method')+2]
 if '/pulls?' in path: result=[pull()] if s['pr'] else []
 elif path=='repos/owner/repo/pulls' and method=='POST':
  body=json.load(sys.stdin); assert not s['pr']; s.update(pr=True,branch=body['head']); save(); result={{'number':1}}
 elif path=='repos/owner/repo/pulls/1' and method=='GET': result=pull()
 elif '/compare/' in path and method=='GET': result={{'status':'ahead'}}
 elif path.endswith('/update-branch') and method=='PUT': raise Exception('update-branch must not be called')
 elif path.endswith('/merge') and method=='PUT':
  body=json.load(sys.stdin); assert body['sha']==s['head'] and body['merge_method']=='merge'
  if mode==6:
   s['merge_rejected']=True; save(); print('Method Not Allowed (HTTP 405)',file=sys.stderr); sys.exit(1)
  if mode==7 and not s['changed']:
   s.update(head=changed,changed=True); save(); print('Conflict (HTTP 409)',file=sys.stderr); sys.exit(1)
  assert mode in (0,3), 'failed, red, conflict or changed CI must not merge'
  assert not counter.exists(), 'merge was repeated'; counter.write_text('1')
  s['merged']=True; save(); subprocess.check_call([git,'--git-dir',bare,'update-ref','refs/heads/main',merged]); result={{'merged':True,'sha':merged}}
 else: raise Exception((method,path))
print(json.dumps(result))
"##,
            state = state.to_string_lossy(),
            count = count.to_string_lossy(),
            trace = trace.to_string_lossy(),
            bare = bare.to_string_lossy(),
        ),
    );
    executable(
        &bin.join("make"),
        &format!(
            "#!/bin/sh\nif [ \"$1\" = upgrade ]; then mkdir -p \"$AC_STORE/runtime/current\"; printf '%s' '{merged}' > \"$AC_STORE/runtime/current/revision\"; fi\n"
        ),
    );
    executable(
        &root.join("fake-systemd-run"),
        "#!/bin/sh\nshift 6\nexec \"$@\"\n",
    );
    executable(
        &root.join("fake-systemctl"),
        "#!/bin/sh\nprintf 'LoadState=loaded\\nActiveState=active\\nSubState=exited\\nResult=success\\nExecMainStatus=0\\n'\n",
    );
    fs::write(
        root.join("repositories.json"),
        json!({"ac":repo}).to_string(),
    )
    .unwrap();
    let stand = if matches!(mode, 1 | 5 | 6) {
        let stand = Overlord::start(&w, vec![]);
        fs::write(
            root.join("repositories.json"),
            json!({"ac":repo}).to_string(),
        )
        .unwrap();
        fs::create_dir(root.join("codex-home")).unwrap();
        fs::write(
            root.join("codex-home/auth.json"),
            json!({"tokens":{"account_id":"account-private"}}).to_string(),
        )
        .unwrap();
        fs::write(
            root.join("agents.json"),
            json!([{"agent":"codex","account":"codex:1a40d318853e04e906f7","enabled":true}])
                .to_string(),
        )
        .unwrap();
        fs::write(root.join("builtin-resume"), "").unwrap();
        stand.set(vec![pane(
            "%5",
            "shell",
            "",
            "running",
            json!({"session_id":null,"pid":77,"started":5,"cwd":root.join("builtin-slots/1")}),
        )]);
        Some(stand)
    } else {
        None
    };
    fs::write(root.join("builtin-landing"), "").unwrap();
    w.stop();
    w.start();
    if mode == 0 {
        use std::io::Write;
        let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "landing-github-provider"])
            .env("AC_STORE", &w.store)
            .env("AC_REPOSITORIES", root.join("repositories.json"))
            .env("AC_LANDING_GITHUB_SLUG", "ac")
            .env("AC_LANDING_GITHUB_REPO", "owner/repo")
            .env("AC_LANDING_GITHUB_CHECKOUT", &repo)
            .env("AC_LANDING_GITHUB_GH", bin.join("gh"))
            .env("AC_LANDING_GITHUB_GIT", bin.join("git"))
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(serde_json::to_string(&json!({"operation":"open","work":{"task":"ws-foreign-task","report":"ws-foreign-report","commit":"f".repeat(40)}})).unwrap().as_bytes()).unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(
            !output.status.success(),
            "foreign report was accepted at the provider boundary"
        );
        assert!(!state.exists(), "foreign report touched the GitHub fixture");
    }
    w.apply(
        "builtin-pickup",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis_for("ws-request-task")}),
    );
    w.apply("builtin-report","worker-a",json!({"operation":"report","task":"ws-request-task","expected":w.basis_for("ws-request-task"),"sortie":"ws-builtin-pickup","summary":"Done","commit":head,"evidence":[{"reference":"fixture","observation":"Done"}]}));
    if matches!(mode, 2 | 4 | 7) {
        let deadline = Instant::now() + Duration::from_secs(30);
        if mode == 4 {
            loop {
                let view = w.show();
                let seen = view["conditions"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|c| c["subject"] == "red main");
                if seen || Instant::now() >= deadline {
                    assert!(seen, "red main must be visible on the board");
                    break;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        } else {
            std::thread::sleep(Duration::from_secs(6));
        }
        assert!(!count.exists(), "changed or red main must not merge");
        assert_request_phase(&w);
        if mode == 4 {
            assert!(fs::read_to_string(&trace).unwrap().lines().next().is_some());
        }
        return;
    }
    if let Some(stand) = stand {
        let (_, record) = worker_record(&stand, "ws-request-task");
        assert_eq!(record["resume_commit"], head);
        let entered = worker_entry(&stand);
        let name = entered["text"]
            .as_str()
            .unwrap()
            .split_whitespace()
            .last()
            .unwrap()
            .to_owned();
        let files = root.join("builtin-slots/1/tree/.worker");
        fs::write(files.join("agent"), "123").unwrap();
        stand.set(vec![pane("%5", "codex", "repair-native", "running", json!({"pid":123,"started":6,"cwd":root.join("builtin-slots/1"),"task":{"finished_at":null}}))]);
        until("repair registration", || {
            w.credential(&name).exists().then_some(())
        });
        w.apply(
            "builtin-repair-take",
            &name,
            json!({"operation":"take","task":"ws-request-task","expected":w.basis_for("ws-request-task")}),
        );
        let view = w.show();
        let task = &view["journal"]["tasks"][0];
        assert_worker_taken(task, &name);
        assert!(!count.exists(), "failed CI must not merge");
        let repair = view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .rev()
            .find(|c| c["thread"] == "ws-request-task" && c["actor"] != "commander")
            .map(|c| c["body"].as_str().unwrap_or("").to_owned())
            .unwrap_or_default();
        if mode == 1 {
            assert!(
                repair.contains("20") && repair.contains("run tests"),
                "test failure must name jobs and run"
            );
        }
        if mode == 5 || mode == 6 {
            assert!(
                repair.contains("\u{C8FC}\u{C778}"),
                "conflict must name owner copy"
            );
        }
        return;
    }
    let deadline = Instant::now() + Duration::from_secs(180);
    while fs::read_to_string(w.store.join("runtime/current/revision"))
        .ok()
        .as_deref()
        != Some(&merged)
    {
        assert!(
            Instant::now() < deadline,
            "builtin did not install; state {:?}; trace {:?}",
            fs::read_to_string(&state),
            fs::read_to_string(&trace)
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(fs::read_to_string(count).unwrap(), "1");
    let observed: serde_json::Value = serde_json::from_slice(&fs::read(&state).unwrap()).unwrap();
    assert!(
        !fs::read_to_string(&trace)
            .unwrap()
            .contains("update-branch"),
        "exact head must merge without update-branch"
    );
    assert_eq!(observed["head"], head);
    if mode == 3 {
        assert_eq!(observed["reruns"], 1, "infra failure reruns once");
    }
    let view = assert_request_phase(&w);
    if mode == 0 {
        assert_eq!(
            view["journal"]["tasks"]
                .as_array()
                .unwrap()
                .iter()
                .find(|t| t["id"] == "ws-foreign-task")
                .unwrap()["state"]["phase"],
            "reported"
        );
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM landing_progress WHERE task='ws-foreign-task'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            0
        );
    }
}

#[test]
fn builtin_provider_merges_exact_sha_and_installs() {
    builtin_provider_flow(0);
}

#[test]
fn builtin_ci_failure_restarts_and_takes_the_same_reported_work() {
    builtin_provider_flow(1);
}

#[test]
fn changed_head_waits_without_merge() {
    builtin_provider_flow(2);
}

#[test]
fn builtin_cancelled_ci_reruns_once_and_installs() {
    builtin_provider_flow(3);
}

#[test]
fn builtin_red_main_freezes_merge_and_shows_on_board() {
    builtin_provider_flow(4);
}

#[test]
fn builtin_conflict_restarts_the_same_reported_work() {
    builtin_provider_flow(5);
}

#[test]
fn builtin_rejected_merge_restarts_the_same_reported_work() {
    builtin_provider_flow(6);
}

#[test]
fn changed_head_during_merge_waits_without_merge() {
    builtin_provider_flow(7);
}
