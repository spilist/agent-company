use super::{
    Workspace,
    delivery::{Overlord, pane, until},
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

fn executable(path: &Path, text: &str) {
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

fn task_basis(w: &Workspace, task: &str) -> serde_json::Value {
    let view = w.show();
    view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task)
        .unwrap()["basis"]["task"]["expected"]
        .clone()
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
        let expected = || {
            let view = w.show();
            view["threads"]
                .as_array()
                .unwrap()
                .iter()
                .find(|t| t["id"] == "ws-foreign-task")
                .unwrap()["basis"]["task"]["expected"]
                .clone()
        };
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
    let count = root.join("builtin-queue-count");
    executable(
        &bin.join("gh"),
        &format!(
            r##"#!/usr/bin/env python3
import json,os,pathlib,subprocess,sys,time,urllib.parse
p=pathlib.Path({state:?}); counter=pathlib.Path({count:?}); bare={bare:?}; git={real_git:?}
s=json.loads(p.read_text()) if p.exists() else {{'pr':False,'merged':False,'removed':False,'queued':False,'branch':None}}
args=sys.argv; method=args[args.index('--method')+1]; path=args[args.index('--method')+2]
head={head:?}; base={base:?}; merged={merged:?}
if '/pulls?' in path:
 pr={{'number':1,'node_id':'PR_1','state':'closed' if s['merged'] else 'open','merged_at':'2026-01-01T00:00:00Z' if s['merged'] else None,'head':{{'ref':s['branch'],'sha':head,'repo':{{'full_name':'owner/repo'}}}},'base':{{'ref':'main','sha':merged if s['merged'] else base,'repo':{{'full_name':'owner/repo'}}}}}}
 result=[pr] if s['pr'] else []
elif path=='repos/owner/repo/pulls' and method=='POST':
 body=json.load(sys.stdin); assert not s['pr']; s.update(pr=True,branch=body['head']); p.write_text(json.dumps(s)); result={{'number':1}}
elif '/rules/branches/' in path:
 result=[{{'type':'merge_queue','ruleset_id':1,'ruleset_source_type':'Repository','ruleset_source':'owner/repo','parameters':{{'grouping_strategy':'ALLGREEN','merge_method':'MERGE','max_entries_to_merge':1,'min_entries_to_merge':1}}}},{{'type':'required_status_checks','ruleset_id':1,'ruleset_source_type':'Repository','ruleset_source':'owner/repo','parameters':{{'required_status_checks':[{{'context':'verify','integration_id':9}}]}}}}]
elif path=='repos/owner/repo/rulesets/1': result={{'id':1,'source_type':'Repository','source':'owner/repo','enforcement':'active','bypass_actors':[]}}
elif path=='graphql':
 body=json.load(sys.stdin)
 if 'enqueuePullRequest' in body['query']:
  assert body['variables']['head']==head and not counter.exists(); counter.write_text('1')
  if {delayed}:
   s['removed']=True; p.write_text(json.dumps(s))
   code="import json,pathlib,time;time.sleep(5);p=pathlib.Path("+repr(str(p))+");s=json.loads(p.read_text());s['queued']=True;p.write_text(json.dumps(s))"
   subprocess.Popen([sys.executable,'-c',code],start_new_session=True,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
   time.sleep(8)
  s['queued']={failure}; s['removed']={immediate}; s['merged']=not (s['queued'] or s['removed']); p.write_text(json.dumps(s));
  if s['merged']: subprocess.check_call([git,'--git-dir',bare,'update-ref','refs/heads/main',merged])
  result={{'data':{{'enqueuePullRequest':{{'mergeQueueEntry':{{'id':'Q'}}}}}}}}
 else:
  result={{'data':{{'repository':{{'pullRequest':{{'id':'PR_1','headRefOid':head,'mergeable':'MERGEABLE','merged':s['merged'],'mergeCommit':{{'oid':merged}} if s['merged'] else None,'mergeQueueEntry':{{'id':'Q','state':'AWAITING_CHECKS'}} if s['queued'] else None,'timelineItems':{{'nodes':[{{'id':'removed-1','reason':'Required check failed'}}] if s['removed'] else []}}}}}}}}}}
  if s['queued']: s['queued']=False; s['removed']=True; p.write_text(json.dumps(s))
elif '/check-runs?' in path: result={{'total_count':1,'check_runs':[{{'name':'verify','app':{{'id':9}},'status':'completed','conclusion':'success'}}]}}
elif '/status?' in path: result={{'total_count':0,'statuses':[]}}
else: raise Exception((method,path))
print(json.dumps(result))
"##,
            state = state.to_string_lossy(),
            count = count.to_string_lossy(),
            bare = bare.to_string_lossy(),
            failure = if mode == 1 { "True" } else { "False" },
            delayed = if mode == 2 { "True" } else { "False" },
            immediate = if mode == 3 { "True" } else { "False" }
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
    let stand = if mode == 1 {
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
    if mode == 2 {
        fs::write(root.join("builtin-delayed"), "").unwrap();
    }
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
        json!({"operation":"take","task":"ws-request-task","expected":task_basis(&w, "ws-request-task")}),
    );
    w.apply("builtin-report","worker-a",json!({"operation":"report","task":"ws-request-task","expected":task_basis(&w, "ws-request-task"),"sortie":"ws-builtin-pickup","summary":"Done","commit":head,"evidence":[{"reference":"fixture","observation":"Done"}]}));
    if mode == 3 {
        let marker = w.store.join("landing-github-enqueue.json");
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let confirmed = fs::read(&marker)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
                .is_some_and(|item| item["entry"] == "Q");
            if confirmed {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "enqueue response was not recorded"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        std::thread::sleep(Duration::from_secs(5));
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
        let view = w.show();
        let task = view["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == "ws-request-task")
            .unwrap();
        assert_eq!(task["state"]["phase"], "reported");
        assert_eq!(fs::read_to_string(count).unwrap(), "1");
        return;
    }
    if mode == 2 {
        let deadline = Instant::now() + Duration::from_secs(30);
        while !count.exists() {
            assert!(Instant::now() < deadline, "enqueue was not attempted");
            std::thread::sleep(Duration::from_millis(50));
        }
        std::thread::sleep(Duration::from_secs(3));
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        let fenced = || {
            db.query_row(
                "SELECT count(*) FROM landing_install_fence WHERE task='ws-request-task'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .unwrap_or(0)
        };
        assert_eq!(
            fenced(),
            1,
            "unrelated removal must not release the uncertain enqueue fence"
        );
        assert_eq!(
            w.show()["journal"]["tasks"][0]["state"]["phase"],
            "reported"
        );
        std::thread::sleep(Duration::from_secs(4));
        assert_eq!(fenced(), 1, "delayed remote enqueue must remain fenced");
        assert_eq!(fs::read_to_string(count).unwrap(), "1");
        return;
    }
    if let Some(stand) = stand {
        let created = until("GitHub CI failure repair worker", || {
            stand.posts(201).first().cloned()
        });
        let record: serde_json::Value =
            serde_json::from_str(created["record"].as_str().unwrap()).unwrap();
        assert_eq!(record["task"], "ws-request-task");
        assert_eq!(record["resume_commit"], head);
        let entered = until("repair worker entry", || {
            stand.posts(200).into_iter().find(|p| {
                p["text"]
                    .as_str()
                    .is_some_and(|s| s.contains(" worker enter ar-"))
            })
        });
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
            json!({"operation":"take","task":"ws-request-task","expected":task_basis(&w, "ws-request-task")}),
        );
        let view = w.show();
        let task = &view["journal"]["tasks"][0];
        assert_eq!(task["state"]["phase"], "running");
        assert_eq!(task["state"]["generation"], 2);
        assert_eq!(
            task["sorties"].as_array().unwrap().last().unwrap()["owner"],
            name
        );
        assert_eq!(fs::read_to_string(count).unwrap(), "1");
        return;
    }
    let deadline = Instant::now() + Duration::from_secs(75);
    while fs::read_to_string(w.store.join("runtime/current/revision"))
        .ok()
        .as_deref()
        != Some(&merged)
    {
        assert!(
            Instant::now() < deadline,
            "builtin did not install; state {:?}",
            fs::read_to_string(&state)
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(fs::read_to_string(count).unwrap(), "1");
    let view = w.show();
    let tasks = view["journal"]["tasks"].as_array().unwrap();
    assert_eq!(
        tasks.iter().find(|t| t["id"] == "ws-request-task").unwrap()["state"]["phase"],
        "reported"
    );
    if mode == 0 {
        assert_eq!(
            tasks.iter().find(|t| t["id"] == "ws-foreign-task").unwrap()["state"]["phase"],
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
fn builtin_provider_publishes_enqueues_and_installs_the_verified_merge() {
    builtin_provider_flow(0);
}

#[test]
fn builtin_queue_failure_restarts_and_takes_the_same_reported_work() {
    builtin_provider_flow(1);
}

#[test]
fn delayed_enqueue_and_unrelated_removal_keep_the_task_fenced() {
    builtin_provider_flow(2);
}

#[test]
fn confirmed_entry_removed_before_observation_stays_unknown() {
    builtin_provider_flow(3);
}
