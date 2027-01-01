use super::*;
#[cfg(target_os = "linux")]
use ac_agents::file_lock::FileLock;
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
#[cfg(target_os = "linux")]
use time::format_description::well_known::Rfc3339;

#[cfg(target_os = "linux")]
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
struct Member {
    w: Workspace,
    stand: crate::overlord::Overlord,
    root: std::path::PathBuf,
    main: String,
    goal: String,
    tasks: Vec<String>,
}

#[cfg(target_os = "linux")]
impl Member {
    fn holding(held: usize) -> Self {
        let w = Workspace::new();
        let stand = crate::overlord::Overlord::start(&w, vec![]);
        crate::seat_loop::enable(&w);
        let main = start(&w);
        let goal = w.apply("goal", "worker-a", interpret(&w, &main));
        let goal = goal["result"]["object"].as_str().unwrap().to_owned();
        let source = w.show()["comments"][0]["source"].clone();
        w.apply("standing-worker", "commander", json!({"operation":"grant","session":"worker-b","scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Standing worker may take ready work."}));
        let root = w.directory.path().to_path_buf();
        let repo = root.join("project");
        fs::create_dir(&repo).unwrap();
        crate::fixture::git(&repo, &["init", "--quiet"]);
        fs::write(repo.join("go"), "").unwrap();
        crate::fixture::git(&repo, &["add", "go"]);
        let first = ["commit", "--quiet", "-m", "fixture"];
        crate::fixture::git(&repo, &first);
        fs::create_dir(root.join("bin")).unwrap();
        crate::fixture::executable::script(root.join("bin/claude"), crate::delivery::worker::AGENT);
        let mut member = Self {
            w,
            stand,
            root,
            main,
            goal,
            tasks: Vec::new(),
        };
        for n in 0..held {
            let key = format!("held-{n}");
            let task = member.open(&key);
            let w = &member.w;
            w.apply(
                &format!("{key}-take"),
                "worker-b",
                json!({"operation":"take","task":task,"expected":member.expected(&task)}),
            );
            w.apply(&format!("{key}-report"), "worker-b", json!({"operation":"report","task":task,"expected":member.expected(&task),"sortie":format!("ws-{key}-take"),"summary":"Finished","evidence":[{"reference":"fixture","observation":"Finished"}]}));
            member.tasks.push(task);
        }
        member
    }

    fn open(&self, key: &str) -> String {
        let mut open = work(&self.w, &self.main, &self.goal);
        open["consumer"] = json!("commander");
        let opened = self.w.apply(key, "worker-a", open);
        opened["result"]["object"].as_str().unwrap().to_owned()
    }

    fn expected(&self, task: &str) -> Value {
        thread(&self.w, task)["basis"]["task"]["expected"].clone()
    }

    fn wake(&self, endpoint: &str) -> std::process::Child {
        let (state, repo) = (self.root.join("wake-state"), self.root.join("project"));
        let bin = self.root.join("bin");
        self.w
            .wake_command(
                &self.stand,
                endpoint,
                &state,
                "worker-b",
                &repo,
                "claude",
                &bin,
            )
            .stdout(Stdio::piped())
            .spawn()
            .unwrap()
    }
}

#[cfg(target_os = "linux")]
fn ended(wake: std::process::Child) -> Value {
    let wake = wake.wait_with_output().unwrap();
    assert!(wake.status.success());
    serde_json::from_slice(&wake.stdout).unwrap()
}

#[cfg(target_os = "linux")]
#[test]
fn a_member_with_many_finished_conversations_starts_before_it_hands_most_of_them_back() {
    let member = Member::holding(8);
    member.open("next");
    let result = ended(member.wake(&member.w.endpoint));
    assert_eq!(result["act"], "ran", "{result}");
    assert_eq!(result["route_return"], json!([]), "{result}");
    let returned = handed_back(&member.w);
    assert_eq!(returned.len(), 8, "{result}");
    let began = fs::metadata(member.root.join("wake-state/cron-cursor")).unwrap();
    let began = time::OffsetDateTime::from(began.modified().unwrap());
    let before = returned
        .iter()
        .filter(|at| time::OffsetDateTime::parse(at, &Rfc3339).unwrap() < began)
        .count();
    assert_eq!(before, 5, "{returned:?} {began}");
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
    assert_ne!(now["generation"], read["generation"]);
    let mut current = give_back.clone();
    current["generation"] = now["generation"].clone();
    w.reject("live-return", "worker-a", current.clone());
    w.reject("stale-return", "worker-a", give_back.clone());
    assert_eq!(thread(&w, task)["session"], "worker-a");
    w.apply("pause", "worker-a", json!({"operation":"wait","task":task,"expected":expected(),"sortie":again,"reason":"Need reply","resume_when":"Answered","uncertain":true}));
    w.reject("late-return", "worker-a", give_back);
    assert_eq!(thread(&w, task)["session"], "worker-a");
    report("second-report", &again);
    w.apply("return", "worker-a", current);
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
    let member = Member::holding(7);
    let w = &member.w;
    let (seen, open) = (Arc::default(), Arc::<AtomicBool>::default());
    let slow = controller_holding_the_sixth_return(&w.endpoint, Arc::clone(&seen), open.clone());
    let first = member.wake(&slow);
    crate::duty::until("the sixth return", 30, || seen.load(Ordering::SeqCst) >= 6);
    let last = &member.tasks[6];
    w.apply("reject", "commander", json!({"operation":"assess","task":last,"expected":member.expected(last),"report":"ws-held-6-report","verdict":"reject","summary":"Not yet","evidence":[{"reference":"fixture","observation":"Counterexample: Lost input.\nRuled out by checking input."}]}));
    let cron = fs::File::open(member.root.join("slots/cron.lock")).unwrap();
    let held = FileLock::attempt(cron).is_err();
    assert!(!member.root.join("wake-state/cron-cursor").exists());
    let second = member.wake(&w.endpoint);
    open.store(true, Ordering::SeqCst);
    let first = ended(first);
    assert_eq!(
        (&first["act"], &first["route_return"]),
        (&json!("idle"), &json!([])),
        "{first}"
    );
    assert_eq!(handed_back(w).len(), 7, "{first}");
    let second = ended(second);
    assert!(held, "no second member while a late return is in flight");
    assert_eq!(second["act"], "ran", "{second}");
    let take = json!({"operation":"take","task":last,"expected":member.expected(last)});
    let refused = w.command("again", "worker-b", take).output().unwrap();
    assert!(!refused.status.success(), "the wake already took it");
    let shown = w.show();
    let sortie = shown["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["id"] == last.as_str())
        .unwrap()["current_sortie"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply("again-wait", "worker-b", json!({"operation":"wait","task":last,"expected":member.expected(last),"sortie":sortie,"reason":"Need an answer","resume_when":"Main replies","uncertain":true}));
    assert_eq!(thread(w, last)["session"], "worker-b", "{second}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_lost_take_reply_leaves_one_committed_sortie_for_the_next_wake() {
    let member = Member::holding(0);
    let task = member.open("lost");
    let (endpoint, _) = narrow::recorded(&member.w.endpoint, narrow::Link::DropWriteReply);
    let lost = ended(member.wake(&endpoint));
    assert_eq!(lost["act"], "take_failed", "{lost}");
    assert_eq!(lost["released"], true);
    assert!(!member.root.join("wake-state/cron-cursor").exists());
    let current = || {
        let shown = member.w.show();
        let row = found(&shown["journal"], "tasks", "id", &task);
        assert_eq!(row["state"]["phase"], "running");
        let sorties = row["sorties"].as_array().unwrap();
        assert_eq!(sorties.len(), 1);
        assert_eq!(sorties[0]["owner"], "worker-b");
        assert_eq!(row["current_sortie"], sorties[0]["id"]);
        row["current_sortie"].clone()
    };
    let original = current();
    let next = ended(member.wake(&member.w.endpoint));
    assert_eq!(next["act"], "ran", "{next}");
    assert_eq!(next["ended"]["exit"], 7, "{next}");
    let prompt = fs::read_to_string(member.root.join("slots/1/tree/seen")).unwrap();
    assert!(prompt.contains(original.as_str().unwrap()), "{prompt}");
    assert_eq!(current(), original);
}
