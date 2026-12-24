use super::*;
use std::process::Command;
#[cfg(target_os = "linux")]
use std::{
    io::{Read, Write},
    net::{Shutdown, TcpListener, TcpStream},
    process::Stdio,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};
use time::format_description::well_known::Rfc3339;

const HELD: usize = 8;

fn handed_back(w: &Workspace) -> Vec<String> {
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.prepare(
        "SELECT json_extract(receipt,'$.recorded_at') FROM workspace_requests
         WHERE json_extract(request,'$.command.operation')='return_thread' ORDER BY sequence",
    )
    .unwrap()
    .query_map([], |row| row.get(0))
    .unwrap()
    .collect::<Result<_, _>>()
    .unwrap()
}

#[cfg(target_os = "linux")]
#[test]
fn a_member_with_many_finished_conversations_starts_before_it_hands_most_of_them_back() {
    for ready in [true, false] {
        let w = Workspace::new();
        crate::seat_loop::enable(&w);
        let main = start(&w);
        let goal = w.apply("goal", "worker-a", interpret(&w, &main));
        let goal = goal["result"]["object"].as_str().unwrap().to_owned();
        let open = |key: &str| -> String {
            let opened = w.apply(key, "worker-a", work(&w, &main, &goal));
            opened["result"]["object"].as_str().unwrap().to_owned()
        };
        let source = w.show()["comments"][0]["source"].clone();
        w.apply("standing-worker", "commander", json!({"operation":"grant","session":"worker-b","scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Standing worker may take ready work."}));
        for n in 0..HELD {
            let key = format!("held-{n}");
            let task = open(&key);
            let expected = || thread(&w, &task)["basis"]["task"]["expected"].clone();
            w.apply(
                &format!("{key}-take"),
                "worker-b",
                json!({"operation":"take","task":task,"expected":expected()}),
            );
            w.apply(&format!("{key}-report"), "worker-b", json!({"operation":"report","task":task,"expected":expected(),"sortie":format!("ws-{key}-take"),"summary":"Finished","evidence":[{"reference":"fixture","observation":"Finished"}]}));
        }
        if ready {
            open("next");
        }
        let root = w.directory.path();
        let repo = root.join("project");
        fs::create_dir(&repo).unwrap();
        for args in [
            &["init", "--quiet"][..],
            &["commit", "--quiet", "--allow-empty", "-m", "fixture"],
        ] {
            let mut git = Command::new("git");
            git.arg("-C")
                .arg(&repo)
                .args(["-c", "user.name=T", "-c", "user.email=fixture"]);
            assert!(git.args(args).status().unwrap().success());
        }
        let bin = root.join("bin");
        fs::create_dir(&bin).unwrap();
        std::os::unix::fs::symlink("/usr/bin/true", bin.join("claude")).unwrap();
        let began = root.join("wake-state/cron-cursor");
        let wake = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["worker", "cron"])
            .arg(root.join("wake-state"))
            .arg(&w.endpoint)
            .arg(w.credential("worker-b"))
            .arg(&repo)
            .arg("claude")
            .env("AC_SLOTS", root.join("slots"))
            .env("AC_WORKER_LOADAVG_FILE", "/nonexistent")
            .env("HOME", "/nonexistent")
            .env("AC_SLOT_COUNT", "2")
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&wake.stderr);
        assert!(wake.status.success(), "{said}");
        let result: Value = serde_json::from_slice(&wake.stdout).unwrap();
        assert_eq!(result["route_return"], json!([]), "{result}");
        let returned = handed_back(&w);
        assert_eq!(returned.len(), HELD, "{result}");
        if ready {
            assert_eq!(result["act"], "ran", "{result}");
            let began = fs::metadata(&began).unwrap().modified().unwrap();
            let began = time::OffsetDateTime::from(began);
            let before = returned
                .iter()
                .filter(|at| time::OffsetDateTime::parse(at, &Rfc3339).unwrap() < began)
                .count();
            assert_eq!(before, 5, "{returned:?} {began}");
        } else {
            assert_eq!(result["act"], "idle", "{result}");
            assert!(!began.exists());
        }
    }
}

#[test]
fn a_return_read_before_the_same_session_took_the_work_again_is_refused_while_it_runs() {
    let w = Workspace::new();
    w.open();
    let task = "ws-request-task";
    let expected = || thread(&w, task)["basis"]["task"]["expected"].clone();
    let take = |key: &str| {
        w.apply(
            key,
            "worker-a",
            json!({"operation":"take","task":task,"expected":expected()}),
        )["result"]["key"]
            .clone()
    };
    let report = |key: &str, sortie: &Value| {
        w.apply(key, "worker-a", json!({"operation":"report","task":task,"expected":expected(),"sortie":sortie,"summary":"Finished","evidence":[{"reference":"fixture","observation":"Finished"}]}));
    };
    report("first-report", &take("first-take"));
    let read = thread(&w, task);
    let give_back = json!({"operation":"return_thread","thread":task,"generation":read["generation"],"session":"worker-a"});
    w.apply("reject", "commander", json!({"operation":"assess","task":task,"expected":expected(),"report":"ws-first-report","verdict":"reject","summary":"Not yet","evidence":[{"reference":"fixture","observation":"Counterexample: Lost input.\nRuled out by checking input."}]}));
    let again = take("second-take");
    let now = thread(&w, task);
    assert_eq!(now["generation"], read["generation"], "the take keeps it");
    w.reject("stale-return", "worker-a", give_back.clone());
    assert_eq!(thread(&w, task)["session"], "worker-a");
    report("second-report", &again);
    w.apply("return", "worker-a", give_back);
}

#[cfg(target_os = "linux")]
fn controller_holding_the_sixth_return(
    endpoint: &str,
    seen: Arc<AtomicUsize>,
    open: Arc<AtomicBool>,
) -> String {
    let (address, path) = endpoint
        .strip_prefix("http://")
        .unwrap()
        .split_once('/')
        .unwrap();
    let address = address.to_owned();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let slow = format!("http://{}/{path}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for client in listener.incoming() {
            let mut client = client.unwrap();
            let mut server = TcpStream::connect(&address).unwrap();
            let (seen, open) = (seen.clone(), open.clone());
            let mut back = server.try_clone().unwrap();
            let mut to = client.try_clone().unwrap();
            std::thread::spawn(move || {
                let _ = std::io::copy(&mut back, &mut to);
                let _ = to.shutdown(Shutdown::Both);
            });
            std::thread::spawn(move || {
                let mut chunk = [0; 65536];
                while let Ok(n @ 1..) = client.read(&mut chunk) {
                    if String::from_utf8_lossy(&chunk[..n]).contains("return_thread")
                        && seen.fetch_add(1, Ordering::SeqCst) == 5
                    {
                        while !open.load(Ordering::SeqCst) {
                            std::thread::sleep(Duration::from_millis(20));
                        }
                    }
                    if server.write_all(&chunk[..n]).is_err() {
                        break;
                    }
                }
            });
        }
    });
    slow
}

#[cfg(target_os = "linux")]
#[test]
fn an_idle_wake_returns_its_last_routes_before_the_next_wake_can_start_a_member() {
    let w = Workspace::new();
    crate::seat_loop::enable(&w);
    let main = start(&w);
    let goal = w.apply("goal", "worker-a", interpret(&w, &main));
    let goal = goal["result"]["object"].as_str().unwrap().to_owned();
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("standing-worker", "commander", json!({"operation":"grant","session":"worker-b","scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Standing worker may take ready work."}));
    let expected = |task: &str| thread(&w, task)["basis"]["task"]["expected"].clone();
    let tasks: Vec<String> = (0..7)
        .map(|n| {
            let key = format!("held-{n}");
            let mut open = work(&w, &main, &goal);
            open["consumer"] = json!("commander");
            let task = w.apply(&key, "worker-a", open)["result"]["object"]
                .as_str()
                .unwrap()
                .to_owned();
            w.apply(&format!("{key}-take"), "worker-b", json!({"operation":"take","task":task,"expected":expected(&task)}));
            w.apply(&format!("{key}-report"), "worker-b", json!({"operation":"report","task":task,"expected":expected(&task),"sortie":format!("ws-{key}-take"),"summary":"Finished","evidence":[{"reference":"fixture","observation":"Finished"}]}));
            task
        })
        .collect();
    let root = w.directory.path();
    let repo = root.join("project");
    fs::create_dir(&repo).unwrap();
    for args in [
        &["init", "--quiet"][..],
        &["commit", "--quiet", "--allow-empty", "-m", "fixture"],
    ] {
        let mut git = Command::new("git");
        git.arg("-C")
            .arg(&repo)
            .args(["-c", "user.name=T", "-c", "user.email=fixture"]);
        assert!(git.args(args).status().unwrap().success());
    }
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    std::os::unix::fs::symlink("/usr/bin/true", bin.join("claude")).unwrap();
    let wake = |endpoint: &str| {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["worker", "cron"])
            .arg(root.join("wake-state"))
            .arg(endpoint)
            .arg(w.credential("worker-b"))
            .arg(&repo)
            .arg("claude")
            .env("AC_SLOTS", root.join("slots"))
            .env("AC_WORKER_LOADAVG_FILE", "/nonexistent")
            .env("HOME", "/nonexistent")
            .env("AC_SLOT_COUNT", "2")
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .stdout(Stdio::piped())
            .spawn()
            .unwrap()
    };
    let (seen, open) = (Arc::default(), Arc::<AtomicBool>::default());
    let slow = controller_holding_the_sixth_return(&w.endpoint, Arc::clone(&seen), open.clone());
    let first = wake(&slow);
    crate::duty::until("the sixth return", 30, || seen.load(Ordering::SeqCst) >= 6);
    let last = &tasks[6];
    w.apply("reject", "commander", json!({"operation":"assess","task":last,"expected":expected(last),"report":"ws-held-6-report","verdict":"reject","summary":"Not yet","evidence":[{"reference":"fixture","observation":"Counterexample: Lost input.\nRuled out by checking input."}]}));
    let held = fs::File::open(root.join("slots/cron.lock"))
        .unwrap()
        .try_lock()
        .is_err();
    let second = wake(&w.endpoint);
    open.store(true, Ordering::SeqCst);
    assert!(first.wait_with_output().unwrap().status.success());
    let second: Value = serde_json::from_slice(&second.wait_with_output().unwrap().stdout).unwrap();
    assert!(held, "no second member while a late return is in flight");
    assert_eq!(second["act"], "ran", "{second}");
    w.apply(
        "again",
        "worker-b",
        json!({"operation":"take","task":last,"expected":expected(last)}),
    );
    w.apply("again-wait", "worker-b", json!({"operation":"wait","task":last,"expected":expected(last),"sortie":"ws-again","reason":"Need an answer","resume_when":"Main replies","uncertain":false}));
    assert_eq!(thread(&w, last)["session"], "worker-b", "{second}");
}
