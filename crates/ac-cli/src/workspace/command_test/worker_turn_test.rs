use super::*;
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, process::{Command, Stdio}};

const BODY: &str = r#"/usr/bin/python3
import sys, os, json, time, re, subprocess, uuid
args = sys.argv[1:]
m = re.search(r'Read the file (.+) and do what it says\.', args[-1] if args else '')
prompt = open(m.group(1)).read() if m else ''
def rx(pat):
    mm = re.search(pat, prompt)
    if not mm: raise SystemExit('missing ' + pat)
    return mm.group(1)
key = rx(r'KEY is (\S+) and TASK is')
task = rx(r'KEY is \S+ and TASK is ([^.\s]+)')
endpoint = rx(r'ENDPOINT is `([^`]+)`')
ac = rx(r'AC is `([^`]+)`')
files = rx(r'Write request files in ([^.\n]+)')
store = os.path.dirname(os.path.dirname(key))
open(os.path.join(store, 'turn-argv.txt'), 'a').write(json.dumps(sys.argv[1:]) + '\n')
def apply(command):
    path = os.path.join(files, 'req-' + uuid.uuid4().hex + '.json')
    open(path, 'w').write(json.dumps({'key': 'turn-' + uuid.uuid4().hex, 'command': command}))
    p = subprocess.run([ac, 'workspace', 'apply', endpoint, key, path], capture_output=True, text=True)
    if p.returncode != 0: raise RuntimeError(p.stderr + p.stdout)
    return json.loads(p.stdout)
def view():
    p = subprocess.run([ac, 'workspace', 'task', endpoint, key, task], capture_output=True, text=True)
    if p.returncode != 0: raise RuntimeError(p.stderr + p.stdout)
    return json.loads(p.stdout)
def expected(v):
    return next(x for x in v['threads'] if x['target'] == {'kind':'task','id':task})['basis']['task']['expected']
print(json.dumps({'thread_id':'thread-turn-1'}), flush=True)
for _ in range(200):
    if os.path.exists(key): break
    time.sleep(0.05)
else: raise SystemExit('no credential')
open(os.path.join(store, 'turn-pids.txt'), 'a').write(str(os.getpid()) + '\n')
v = view()
if '--- message ' not in prompt:
    if 'DIRTY-SLOT' in json.dumps(v):
        open('dirty.txt', 'w').write('uncommitted')
    t = v['journal']['tasks'][0]
    if t['state']['phase'] == 'ready':
        apply({'operation':'take','task':task,'expected':expected(v)})
        v = view(); t = v['journal']['tasks'][0]
    req = json.dumps(t['revisions'][-1])
    if 'WAIT-FIRST' in req:
        apply({'operation':'wait','task':task,'expected':expected(v),'sortie':t['current_sortie'],
               'reason':'Need correction','resume_when':'Main sends correction','uncertain':False})
        if 'WAIT-SURVIVOR' in req:
            child = subprocess.Popen(['/bin/sleep','5'], stdout=sys.stdout, stderr=sys.stderr)
            open(os.path.join(store, 'turn-survivors.txt'), 'a').write(str(child.pid) + '\n')
    elif 'MID-ACK' in req:
        for _ in range(100):
            cs = [x for x in view()['comments'] if x['id'] == 'correction']
            if cs: break
            time.sleep(0.05)
        else:
            raise SystemExit('no mid message')
        c = cs[0]
        apply({'operation':'acknowledge','thread':task,'comment':'correction','digest':c['source']['snapshot']})
        sys.exit(3)
    else:
        time.sleep(1.5)
    print(json.dumps({'type':'turn.completed','usage':{'input_tokens':10,'cached_input_tokens':5,'output_tokens':2}}), flush=True)
    print(json.dumps({'type':'item.completed','item':{'type':'agent_message','text':'turn 1'}}), flush=True)
    sys.exit(0)
blocks = re.findall(r'--- message (\S+) from (\S+) \(digest (\S+)\) ---\n(.*?)(?=\n--- message |\nacknowledge:|\Z)', prompt, re.S)
if not blocks: raise SystemExit('no correction in resume')
correction = ''
for cid, actor, digest, body in blocks:
    apply({'operation':'acknowledge','thread':task,'comment':cid,'digest':digest})
    correction = body.strip()
if 'STOP-ALWAYS' in correction or ('STOP-ONCE' in correction and not os.path.exists(os.path.join(store, 'stop-once'))):
    open(os.path.join(store, 'stop-once'), 'w').write('1')
    if 'SPAWN-ON-STOP' in correction:
        child = subprocess.Popen(['/bin/sleep','5'], stdout=sys.stdout, stderr=sys.stderr)
        open(os.path.join(store, 'turn-survivors.txt'), 'a').write(str(child.pid) + '\n')
    sys.exit(0)
v = view(); t = v['journal']['tasks'][0]
apply({'operation':'report','task':task,'expected':expected(v),'sortie':t['current_sortie'],
       'summary':'Applied: ' + correction,'evidence':[{'reference':'correction','observation':'applied in next turn'}]})
if 'SPAWN-AFTER-REPORT' in correction:
    child = subprocess.Popen(['/bin/sleep','5'], stdout=sys.stdout, stderr=sys.stderr)
    open(os.path.join(store, 'turn-survivors.txt'), 'a').write(str(child.pid) + '\n')
print(json.dumps({'type':'turn.completed','usage':{'input_tokens':10,'cached_input_tokens':5,'output_tokens':2}}), flush=True)
print(json.dumps({'type':'item.completed','item':{'type':'agent_message','text':'reported'}}), flush=True)
"#;

struct Fixture {
    w: Workspace,
    stand: Overlord,
    root: PathBuf,
}

fn setup_mode(requirements: &str, wake: bool) -> Fixture {
    let mut w = Workspace::empty();
    if wake {
        fs::write(w.directory.path().join("turn-wake"), "").unwrap();
    }
    let stand = Overlord::start(&w, vec![]);
    w.start();
    let root = fs::canonicalize(w.directory.path()).unwrap();
    let (project, bin) = (root.join("project"), root.join("bin"));
    fs::create_dir_all(&project).unwrap();
    fs::create_dir_all(&bin).unwrap();
    super::git(&project, &["init", "--quiet"]);
    super::git(&project, &["commit", "--quiet", "--allow-empty", "--message", "First"]);
    fs::write(bin.join("codex"), format!("#!{BODY}")).unwrap();
    fs::set_permissions(bin.join("codex"), fs::Permissions::from_mode(0o755)).unwrap();
    w.apply("request", "commander", json!({"operation":"open","title":"Turn task","body":"Write a note","requirements":requirements,"consumer":"commander"}));
    super::register_starter(&w);
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("z-manage", "commander", json!({"operation":"grant","session":STARTER,"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"The starter manages this task"}));
    w.apply("main-commission", "commander", json!({"operation":"commission","role":"main","sessions":[STARTER],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":w.show()["comments"][0]["source"],"reason":"Main owns returned conversations"}));
    w.apply("main-bind", STARTER, json!({"operation":"bind","commission":"main-commission","generation":0,"session":STARTER,"reason":"Main is active","evidence":[{"reference":"fixture","observation":"Main is registered"}]}));
    Fixture { w, stand, root }
}

fn setup(requirements: &str) -> Fixture {
    setup_mode(requirements, false)
}

fn setup_wake(requirements: &str) -> Fixture {
    setup_mode(requirements, true)
}

fn command(f: &Fixture, args: &[&str]) -> Command {
    let store = f.w.store.to_str().unwrap();
    let key = f.w.credential(STARTER);
    let key = key.to_str().unwrap();
    let mut command = super::worker(&f.w, "", args);
    command.args(["turn", store, &f.w.endpoint, key, "w-turn", TASK]);
    command
}

fn assert_zero_slot(f: &Fixture) {
    let slots = f.root.join("slots");
    assert_eq!(super::worker_roots_test::token_at(&slots, "w-turn"), "");
    let state: Value = serde_json::from_slice(&fs::read(slots.join("state.json")).unwrap()).unwrap();
    assert!(state["slots"].as_array().unwrap().iter().all(|s| s["holder"].is_null()));
}

fn pids_dead(f: &Fixture) {
    let path = f.w.store.join("turn-pids.txt");
    if let Ok(text) = fs::read_to_string(path) {
        for line in text.lines() {
            let pid: u32 = line.parse().unwrap();
            assert!(!Path::new(&format!("/proc/{pid}")).exists(), "pid {pid} still exists");
        }
    }
}

fn report_summary(w: &Workspace) -> String {
    let view = w.show();
    view["journal"]["tasks"][0]["latest_report"].as_str().map_or_else(String::new, |id| {
        view["journal"]["tasks"][0]["reports"].as_array().unwrap().iter()
            .find(|r| r["id"] == id).unwrap()["summary"].as_str().unwrap().to_owned()
    })
}

#[test]
fn a_real_ac_task_finishes_in_two_noninteractive_turns_with_a_correction() {
    let f = setup("Finish after a correction.");
    let first = command(&f, &[])
        .stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    super::until("the worker takes the task", || {
        let v = f.w.show();
        (v["journal"]["tasks"][0]["state"]["phase"] == json!("running")).then_some(())
    });
    f.w.apply("correction", "commander", json!({"operation":"comment","thread":TASK,"body":"CORRECTION: use the dated note"}));
    let out = first.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let between: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!((between["standing"].clone(), between["turn"].clone(), between["session"].clone()), (json!("between"), json!(1), json!("thread-turn-1")));
    assert_zero_slot(&f);
    let record: Value = serde_json::from_slice(&fs::read(f.w.store.join("worker-turns/w-turn.json")).unwrap()).unwrap();
    assert_eq!(record["status"], "between");
    assert!(record["pid"].is_null());
    assert!(f.stand.posts(201).is_empty() && f.stand.posts(200).is_empty(), "turn mode opens no window");

    let second = command(&f, &[]).output().unwrap();
    assert!(second.status.success(), "{}", String::from_utf8_lossy(&second.stderr));
    let done: Value = serde_json::from_slice(&second.stdout).unwrap();
    assert_eq!((done["standing"].clone(), done["turn"].clone(), done["session"].clone()), (json!("released"), json!(2), json!("thread-turn-1")));
    assert_zero_slot(&f);
    assert!(!f.w.store.join("worker-turns/w-turn.json").exists());
    let view = f.w.show();
    assert!(report_summary(&f.w).contains("CORRECTION: use the dated note"), "{view}");
    let comment = view["comments"].as_array().unwrap().iter().find(|c| c["id"] == "correction").unwrap();
    assert!(comment["acknowledged_by"].as_array().unwrap().iter().any(|a| a == "w-turn"), "{comment}");
    let grant = view["grants"]
        .as_array()
        .unwrap()
        .iter()
        .find(|grant| grant["id"] == "w-turn-turn-grant")
        .expect("the turn worker grant is recorded");
    assert!(grant["revoked_at"].is_string(), "{grant}");
    assert!(!f.w.credential("w-turn").exists());
    let argv: Vec<Value> = fs::read_to_string(f.w.store.join("turn-argv.txt"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(argv.len(), 2, "{argv:?}");
    assert!(argv[0].as_array().unwrap().iter().any(|a| a == "--dangerously-bypass-approvals-and-sandbox"));
    assert!(argv[1].as_array().unwrap().iter().any(|a| a == "resume"));
    assert!(argv[1].as_array().unwrap().iter().any(|a| a == "thread-turn-1"));
    pids_dead(&f);
}

#[test]
fn a_waiting_turn_releases_its_slot_and_resumes_the_same_session() {
    let f = setup("WAIT-FIRST then finish.");
    let first = command(&f, &[]).output().unwrap();
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    let waited: Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!((waited["standing"].clone(), waited["turn"].clone()), (json!("waiting"), json!(1)));
    assert_eq!(f.w.show()["journal"]["tasks"][0]["state"]["phase"], "waiting");
    assert_zero_slot(&f);
    let record: Value = serde_json::from_slice(&fs::read(f.w.store.join("worker-turns/w-turn.json")).unwrap()).unwrap();
    assert_eq!(record["status"], "waiting");
    assert!(record["pid"].is_null());

    f.w.apply("correction", "commander", json!({"operation":"comment","thread":TASK,"body":"CORRECTION after wait"}));
    let second = command(&f, &[]).output().unwrap();
    assert!(second.status.success(), "{}", String::from_utf8_lossy(&second.stderr));
    let done: Value = serde_json::from_slice(&second.stdout).unwrap();
    assert_eq!((done["standing"].clone(), done["turn"].clone(), done["session"].clone()), (json!("released"), json!(2), json!("thread-turn-1")));
    assert_zero_slot(&f);
    assert!(report_summary(&f.w).contains("CORRECTION after wait"));
    pids_dead(&f);
}

fn pass_command(f: &Fixture) -> Command {
    let store = f.w.store.to_str().unwrap();
    let key = f.w.credential(STARTER);
    let key = key.to_str().unwrap();
    let mut command = super::worker(&f.w, "", &[]);
    command.args(["pass", store, &f.w.endpoint, key, "w-turn"]);
    command
}

fn pids(f: &Fixture) -> Vec<u32> {
    fs::read_to_string(f.w.store.join("turn-pids.txt"))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.parse().ok())
        .collect()
}

fn survivor_pids(f: &Fixture) -> Vec<u32> {
    fs::read_to_string(f.w.store.join("turn-survivors.txt"))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.parse().ok())
        .collect()
}

fn wait_pid_gone(pid: u32) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while std::time::Instant::now() < deadline {
        let gone = match fs::read_to_string(format!("/proc/{pid}/stat")) {
            Err(_) => true,
            Ok(text) => text
                .rsplit_once(')')
                .and_then(|(_, rest)| rest.split_whitespace().next())
                .is_some_and(|state| state == "Z"),
        };
        if gone {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(!Path::new(&format!("/proc/{pid}")).exists(), "survivor pid {pid} still exists");
}

fn wait_survivors_dead(f: &Fixture) {
    for pid in survivor_pids(f) {
        wait_pid_gone(pid);
    }
}

fn output_bounded(mut command: Command, timeout: std::time::Duration) -> std::process::Output {
    use std::io::Read;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let out = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stdout.read_to_end(&mut bytes);
        bytes
    });
    let err = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stderr.read_to_end(&mut bytes);
        bytes
    });
    let deadline = std::time::Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return std::process::Output {
                status,
                stdout: out.join().unwrap(),
                stderr: err.join().unwrap(),
            };
        }
        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("command did not finish within {timeout:?}");
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn concurrent_turn_starts_spawn_one_cli_and_a_live_record_spawns_none() {
    let f = setup("Concurrent start.");
    let one = command(&f, &[]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let two = command(&f, &[]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let (a, b) = (one.wait_with_output().unwrap(), two.wait_with_output().unwrap());
    assert!(a.status.success(), "{}", String::from_utf8_lossy(&a.stderr));
    assert!(b.status.success(), "{}", String::from_utf8_lossy(&b.stderr));
    assert_eq!(pids(&f).len(), 1, "two starts on a fresh task ran one CLI");
    assert_zero_slot(&f);

    let record_path = f.w.store.join("worker-turns/w-turn.json");
    let mut record: Value = serde_json::from_slice(&fs::read(&record_path).unwrap()).unwrap();
    let mut sleeper = std::process::Command::new("/bin/sleep").arg("10").spawn().unwrap();
    record["status"] = json!("running");
    record["pid"] = json!(sleeper.id());
    record["start_ticks"] = Value::Null;
    fs::write(&record_path, serde_json::to_string(&record).unwrap()).unwrap();
    let live = pass_command(&f).output().unwrap();
    assert!(live.status.success(), "{}", String::from_utf8_lossy(&live.stderr));
    assert_eq!(serde_json::from_slice::<Value>(&live.stdout).unwrap()["standing"], "working");
    assert_eq!(pids(&f).len(), 1, "a recorded live turn is not started twice");
    let _ = sleeper.kill();
    let _ = sleeper.wait();
}

#[test]
fn an_interrupted_turn_keeps_its_correction_pending_until_the_next_turn() {
    let f = setup("Interrupted input.");
    let first = command(&f, &[]).output().unwrap();
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    f.w.apply("correction", "commander", json!({"operation":"comment","thread":TASK,"body":"CORRECTION: exactly once"}));
    let view = f.w.show();
    let comment = view["comments"].as_array().unwrap().iter().find(|c| c["id"] == "correction").unwrap();
    let digest = comment["source"]["snapshot"].as_str().unwrap();
    let record_path = f.w.store.join("worker-turns/w-turn.json");
    let mut record: Value = serde_json::from_slice(&fs::read(&record_path).unwrap()).unwrap();
    let mut dead = std::process::Command::new("/bin/true").spawn().unwrap();
    let dead_pid = dead.id();
    dead.wait().unwrap();
    record["status"] = json!("running");
    record["pid"] = json!(dead_pid);
    record["in_flight"] = json!([{"id":"correction","digest":digest}]);
    fs::write(&record_path, serde_json::to_string(&record).unwrap()).unwrap();
    let second = pass_command(&f).output().unwrap();
    assert!(second.status.success(), "{}", String::from_utf8_lossy(&second.stderr));
    let done: Value = serde_json::from_slice(&second.stdout).unwrap();
    assert_eq!((done["standing"].clone(), done["turn"].clone(), done["session"].clone()), (json!("released"), json!(2), json!("thread-turn-1")));
    assert_eq!(pids(&f).len(), 2, "the correction was delivered by one new turn");
    assert_zero_slot(&f);
    assert!(report_summary(&f.w).contains("CORRECTION: exactly once"));
    let view = f.w.show();
    let comment = view["comments"].as_array().unwrap().iter().find(|c| c["id"] == "correction").unwrap();
    assert_eq!(comment["acknowledged_by"], json!(["w-turn"]));
}

#[test]
fn launcher_records_pid_before_exec_and_closes_without_execing_when_parent_dies() {
    let dir = tempfile::tempdir().unwrap();
    let pidfile = dir.path().join("pid");
    let side = dir.path().join("side");
    let ac = env!("CARGO_BIN_EXE_ac");
    let command = |extra: &mut std::process::Command| {
        extra.args(["worker", "_turn-exec"]).arg(&pidfile).args(["/usr/bin/touch"]).arg(&side);
    };
    let mut first = std::process::Command::new(ac);
    command(&mut first);
    let mut first = first.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    super::until("the launcher pid file", || pidfile.exists().then_some(()));
    drop(first.stdin.take());
    assert!(!first.wait().unwrap().success());
    assert!(!side.exists(), "no CLI ran without go");

    let _ = fs::remove_file(&pidfile);
    let mut second = std::process::Command::new(ac);
    command(&mut second);
    let mut second = second.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    super::until("the second launcher pid file", || pidfile.exists().then_some(()));
    use std::io::Write;
    second.stdin.take().unwrap().write_all(b"go\n").unwrap();
    assert!(second.wait().unwrap().success());
    super::until("the released command side effect", || side.exists().then_some(()));
}

const FAIL_BODY: &str = "/usr/bin/python3\nimport sys\nsys.exit(3)\n";

#[test]
fn a_failed_start_keeps_a_failed_record_and_releases_the_slot() {
    let f = setup("Failed start.");
    fs::write(f.root.join("bin/codex"), format!("#!{FAIL_BODY}")).unwrap();
    let out = command(&f, &[]).output().unwrap();
    assert!(!out.status.success());
    let result: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(result["standing"], "failed");
    assert_zero_slot(&f);
    let record: Value = serde_json::from_slice(&fs::read(f.w.store.join("worker-turns/w-turn.json")).unwrap()).unwrap();
    assert_eq!(record["status"], "failed");
    assert!(record["error"].as_str().is_some_and(|e| !e.is_empty()));
    assert!(record["pid"].is_null() && record["start_ticks"].is_null());
    assert!(record["owner_pid"].is_null() && record["owner_start"].is_null());
    assert_eq!(pids(&f).len(), 0);
}

#[test]
fn an_expired_orphan_turn_is_killed_on_reconcile() {
    let f = setup("Orphan timeout.");
    let first = command(&f, &[]).output().unwrap();
    assert!(first.status.success());
    let mut sleeper = std::process::Command::new("/bin/sleep").arg("20").spawn().unwrap();
    let record_path = f.w.store.join("worker-turns/w-turn.json");
    let mut record: Value = serde_json::from_slice(&fs::read(&record_path).unwrap()).unwrap();
    record["status"] = json!("running");
    record["pid"] = json!(sleeper.id());
    record["start_ticks"] = Value::Null;
    record["owner_pid"] = Value::Null;
    record["owner_start"] = Value::Null;
    let old = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64)
        .saturating_sub(1_801_000);
    record["started_ms"] = json!(old);
    fs::write(&record_path, serde_json::to_string(&record).unwrap()).unwrap();
    let out = pass_command(&f).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let after: Value = serde_json::from_slice(&fs::read(&record_path).unwrap()).unwrap();
    assert_eq!(after["status"], "between");
    assert!(after["error"].as_str().unwrap().contains("time limit"));
    let _ = sleeper.wait();
    assert!(!Path::new(&format!("/proc/{}", sleeper.id())).exists());
}

#[test]
fn a_dirty_turn_slot_stays_held_until_the_tree_is_clean() {
    let f = setup("DIRTY-SLOT");
    let first = command(&f, &[]).output().unwrap();
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    let result: Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!(result["standing"], "between");
    assert!(result["says"].as_str().unwrap().contains("slot kept"));
    let slots = f.root.join("slots");
    assert!(!super::worker_roots_test::token_at(&slots, "w-turn").is_empty());
    let dirty = f.root.join("slots/1/tree/dirty.txt");
    assert!(dirty.exists());
    fs::remove_file(dirty).unwrap();
    let second = pass_command(&f).output().unwrap();
    assert!(second.status.success(), "{}", String::from_utf8_lossy(&second.stderr));
    assert_zero_slot(&f);
}

const FAIL_AFTER_SESSION: &str = "/usr/bin/python3\nimport json, sys\nprint(json.dumps({'thread_id':'thread-fail-1'}), flush=True)\nsys.exit(3)\n";

#[test]
fn a_failure_after_the_session_event_keeps_the_failed_record() {
    let f = setup("Failed after session.");
    fs::write(f.root.join("bin/codex"), format!("#!{FAIL_AFTER_SESSION}")).unwrap();
    let out = command(&f, &[]).output().unwrap();
    assert!(!out.status.success(), "out={} err={}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let result: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(result["standing"], "failed");
    assert_eq!(result["session"], "thread-fail-1");
    assert_zero_slot(&f);
    let record: Value = serde_json::from_slice(&fs::read(f.w.store.join("worker-turns/w-turn.json")).unwrap()).unwrap();
    assert_eq!(record["status"], "failed");
    assert_eq!(record["provider_session"], "thread-fail-1");
    assert!(record["error"].as_str().is_some_and(|e| e.contains("status 3")));
    assert!(record["pid"].is_null() && record["start_ticks"].is_null());
    assert!(record["owner_pid"].is_null() && record["owner_start"].is_null());
    let view = f.w.show();
    let thread = &view["threads"][0];
    assert_ne!(thread["session"], "w-turn", "{thread}");
    let grant = view["grants"]
        .as_array()
        .unwrap()
        .iter()
        .find(|grant| grant["id"] == "w-turn-turn-grant")
        .expect("the failed turn worker grant is recorded");
    assert!(!grant["revoked_at"].is_null(), "{grant}");
    assert!(!f.w.credential("w-turn").exists());
}

#[test]
fn a_message_the_worker_already_acknowledged_mid_turn_is_not_redelivered() {
    let f = setup("Ack in turn.");
    let first = command(&f, &[]).output().unwrap();
    assert!(first.status.success());
    f.w.apply("correction", "commander", json!({"operation":"comment","thread":TASK,"body":"already acked"}));
    let view = f.w.show();
    let digest = view["comments"].as_array().unwrap().iter().find(|c| c["id"] == "correction").unwrap()["source"]["snapshot"].as_str().unwrap().to_owned();
    f.w.apply("ack-mid", "w-turn", json!({"operation":"acknowledge","thread":TASK,"comment":"correction","digest":digest}));
    let second = pass_command(&f).output().unwrap();
    assert!(second.status.success(), "{}", String::from_utf8_lossy(&second.stderr));
    let result: Value = serde_json::from_slice(&second.stdout).unwrap();
    assert_eq!(result["standing"], "between");
    assert_eq!(result["turn"], 1);
    assert_eq!(pids(&f).len(), 1, "no redundant turn for an acknowledged message");
}

#[test]
fn a_reported_turn_with_a_surviving_output_child_releases_its_slot() {
    let f = setup("Finish after a correction.");
    let first = output_bounded(command(&f, &[]), std::time::Duration::from_secs(20));
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    f.w.apply(
        "correction",
        "commander",
        json!({"operation":"comment","thread":TASK,"body":"CORRECTION: SPAWN-AFTER-REPORT report"}),
    );
    let started = std::time::Instant::now();
    let second = output_bounded(command(&f, &[]), std::time::Duration::from_secs(20));
    assert!(second.status.success(), "{}", String::from_utf8_lossy(&second.stderr));
    let done: Value = serde_json::from_slice(&second.stdout).unwrap();
    assert_eq!(
        (done["standing"].clone(), done["turn"].clone(), done["session"].clone()),
        (json!("released"), json!(2), json!("thread-turn-1"))
    );
    assert!(started.elapsed() < std::time::Duration::from_secs(12));
    assert_zero_slot(&f);
    assert!(!f.w.store.join("worker-turns/w-turn.json").exists());
    assert!(report_summary(&f.w).contains("SPAWN-AFTER-REPORT"));
    assert!(!survivor_pids(&f).is_empty());
    wait_survivors_dead(&f);
    pids_dead(&f);
}

#[test]
fn a_waiting_turn_with_a_surviving_output_child_stays_waiting_without_a_rerun() {
    let f = setup("WAIT-FIRST WAIT-SURVIVOR then finish.");
    let started = std::time::Instant::now();
    let first = output_bounded(command(&f, &[]), std::time::Duration::from_secs(20));
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    assert!(started.elapsed() < std::time::Duration::from_secs(12));
    let waited: Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!((waited["standing"].clone(), waited["turn"].clone()), (json!("waiting"), json!(1)));
    assert_zero_slot(&f);
    let record_path = f.w.store.join("worker-turns/w-turn.json");
    let record: Value = serde_json::from_slice(&fs::read(&record_path).unwrap()).unwrap();
    assert_eq!(record["status"], "waiting");
    assert!(record["pid"].is_null() && record["start_ticks"].is_null());
    assert!(record["owner_pid"].is_null() && record["owner_start"].is_null());
    assert!(!survivor_pids(&f).is_empty());
    wait_survivors_dead(&f);
    let before = pids(&f).len();
    assert_eq!(before, 1);
    let later = output_bounded(pass_command(&f), std::time::Duration::from_secs(10));
    assert!(later.status.success(), "{}", String::from_utf8_lossy(&later.stderr));
    let after: Value = serde_json::from_slice(&later.stdout).unwrap();
    assert_eq!(after["standing"], "waiting");
    assert_eq!(pids(&f).len(), before, "a waiting turn with no message is not restarted");
    assert!(record_path.exists());
    let view = f.w.show();
    assert!(view["comments"].as_array().unwrap().iter().all(|comment| {
        !comment["body"]
            .as_str()
            .unwrap_or_default()
            .contains("stopped before completing")
    }));
}

#[test]
fn an_unreported_turn_with_a_surviving_output_child_recovers_on_pass() {
    let f = setup("STOP-ONCE then report.");
    let first = output_bounded(command(&f, &[]), std::time::Duration::from_secs(20));
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    let between: Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!(between["standing"], "between");
    f.w.apply(
        "correction",
        "commander",
        json!({"operation":"comment","thread":TASK,"body":"CORRECTION: STOP-ONCE SPAWN-ON-STOP resume"}),
    );
    let started = std::time::Instant::now();
    let stopped = output_bounded(command(&f, &[]), std::time::Duration::from_secs(20));
    assert!(stopped.status.success(), "{}", String::from_utf8_lossy(&stopped.stderr));
    let interrupted: Value = serde_json::from_slice(&stopped.stdout).unwrap();
    assert_eq!(interrupted["standing"], "interrupted");
    assert!(started.elapsed() < std::time::Duration::from_secs(12));
    let record_path = f.w.store.join("worker-turns/w-turn.json");
    let record: Value = serde_json::from_slice(&fs::read(&record_path).unwrap()).unwrap();
    assert_eq!((record["status"].clone(), record["retries"].clone()), (json!("interrupted"), json!(1)));
    assert_zero_slot(&f);
    assert!(!survivor_pids(&f).is_empty());
    wait_survivors_dead(&f);
    assert_eq!(pids(&f).len(), 2);
    let second = output_bounded(pass_command(&f), std::time::Duration::from_secs(20));
    assert!(second.status.success(), "{}", String::from_utf8_lossy(&second.stderr));
    let done: Value = serde_json::from_slice(&second.stdout).unwrap();
    assert_eq!(done["standing"], "released");
    assert_eq!(pids(&f).len(), 3);
    assert_zero_slot(&f);
    assert!(!record_path.exists());
    assert!(report_summary(&f.w).contains("STOP-ONCE SPAWN-ON-STOP resume"));
    wait_survivors_dead(&f);
    pids_dead(&f);
}

#[path = "worker_turn_test/interrupt.rs"]
mod interrupt;
