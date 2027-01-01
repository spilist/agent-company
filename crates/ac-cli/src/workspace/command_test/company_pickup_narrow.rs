use super::*;
use std::os::unix::fs::PermissionsExt;
use std::sync::{Arc, Mutex};

#[cfg(target_os = "linux")]
#[test]
fn a_wake_reads_only_the_wake_answer_and_refuses_one_without_selection_rows() {
    let w = Workspace::new();
    let stand = crate::overlord::Overlord::start(&w, vec![]);
    crate::seat_loop::enable(&w);
    w.open();
    let apply = |key: &str, actor: &str, command: Value| w.apply(key, actor, command);
    apply(
        "pickup",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    apply(
        "pause",
        "worker-a",
        json!({"operation":"wait","task":"ws-request-task","expected":w.basis(),"sortie":"ws-pickup","uncertain":true,"reason":"A fixture question","resume_when":"Answered"}),
    );
    apply(
        "correction",
        "commander",
        json!({"operation":"comment","thread":"ws-request-task","body":"first correction"}),
    );
    let digest = found(&w.show(), "comments", "id", "correction")["source"]["snapshot"].clone();
    apply(
        "seen",
        "worker-a",
        json!({"operation":"acknowledge","thread":"ws-request-task","comment":"correction","digest":digest}),
    );
    let request = found(&w.show(), "comments", "id", "request")["source"]["snapshot"].clone();
    apply(
        "seen-request",
        "worker-a",
        json!({"operation":"acknowledge","thread":"ws-request-task","comment":"request","digest":request}),
    );
    apply(
        "own",
        "worker-a",
        json!({"operation":"comment","thread":"ws-request-task","body":"my own note"}),
    );
    compare(&w);
    assert_eq!(read(&w, "state?wake=true")["comments"], json!([]));
    apply(
        "amended",
        "commander",
        json!({"operation":"amend","thread":"ws-request-task","comment":"correction","body":"updated correction"}),
    );
    let open = |key: &str| {
        let opened = apply(
            key,
            "commander",
            json!({"operation":"open","title":key,"body":"Work","requirements":"Do it","session":"worker-a","consumer":"commander"}),
        );
        opened["result"]["object"].as_str().unwrap().to_owned()
    };
    let finished = open("finished");
    let basis = || thread(&w, &finished)["basis"]["task"]["expected"].clone();
    let taken = apply(
        "take-finished",
        "worker-a",
        json!({"operation":"take","task":finished,"expected":basis()}),
    );
    apply(
        "report-finished",
        "worker-a",
        json!({"operation":"report","task":finished,"expected":basis(),"sortie":taken["result"]["key"],"summary":"Finished","evidence":[{"reference":"fixture","observation":"Done."}]}),
    );
    assert_eq!(thread(&w, &finished)["session"], "worker-a");

    compare(&w);
    assert_eq!(
        read(&w, "state?wake=true")["comments"][0]["thread"],
        "ws-request-task"
    );

    let root = w.directory.path();
    let repo = root.join("project");
    fs::create_dir(&repo).unwrap();
    let git = |args: &[&str]| crate::fixture::git(&repo, args);
    git(&["init", "--quiet"]);
    git(&["commit", "--quiet", "--allow-empty", "-m", "fixture"]);
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    let cli = bin.join("claude");
    crate::fixture::executable::script(&cli, crate::delivery::worker::AGENT);
    let wake = |endpoint: &str| {
        let mut wake = w.wake_command(
            &stand,
            endpoint,
            &root.join("wake-state"),
            "worker-a",
            &repo,
            "claude",
            &bin,
        );
        wake.env("AC_SLOT_COUNT", "1");
        wake
    };
    let (endpoint, reads) = recorded(&w.endpoint, Link::Whole);
    let output = wake(&endpoint).output().unwrap();
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["act"], "unreadable", "{result}");
    assert!(!root.join("slots/1/tree").exists());
    assert!(!reads.lock().unwrap().is_empty());

    let (endpoint, reads) = recorded(&w.endpoint, Link::Normal);
    let tree = root.join("slots/1/tree");
    let run = |tag: &str| {
        let child = wake(&endpoint)
            .env(tag, "1")
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !fs::read_to_string(tree.join("seen.env"))
            .is_ok_and(|env| env.lines().any(|line| line == tag))
        {
            assert!(std::time::Instant::now() < deadline, "the turn never began");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        fs::write(tree.join("go"), "").unwrap();
        crate::success(child.wait_with_output().unwrap())
    };
    let result = run("TEST_FIRST_WAKE");
    let prompt = fs::read_to_string(tree.join("seen")).unwrap();
    assert_eq!(result["act"], "ran", "{result}");
    assert_eq!(result["ready"], 0, "{result}");
    assert_eq!(result["ended"]["exit"], 7, "{result}");
    assert_eq!(result["route_return"], json!([]), "{result}");
    let stopped = "First work on task ws-request-task with its existing sortie ws-pickup";
    assert!(prompt.contains(stopped), "{prompt}");
    assert!(prompt.contains("Takeable now, none: the wake already took this turn's task."));
    assert_ne!(thread(&w, &finished)["session"], "worker-a");
    assert!(!reads.lock().unwrap().is_empty());
    let full = run("TEST_SECOND_WAKE");
    assert_eq!(full["act"], "ran", "{full}");
    assert_eq!(full["released"], true, "{full}");
    assert!(
        full["saved"]
            .as_str()
            .is_some_and(|s| s.starts_with("saved/"))
    );
    assert!(tree.join("seen").exists());
    fs::set_permissions(&cli, fs::Permissions::from_mode(0o644)).unwrap();
    let failed = wake(&endpoint).env("AC_SLOT_COUNT", "2").output().unwrap();
    let failed: Value = serde_json::from_slice(&failed.stdout).unwrap();
    assert_eq!(failed["act"], "no_cli", "{failed}");
    assert!(failed["held"].as_array().unwrap().is_empty(), "{failed}");
}

pub(in super::super::super) fn compare(w: &Workspace) {
    let (narrow, full) = (read(w, "state?wake=true"), w.show_as("worker-a"));
    assert_eq!(narrow["view"], "wake");
    assert_eq!(narrow["actor"], full["actor"]);
    assert_eq!(narrow["uncovered"], full["uncovered"]);
    let rows = |view: &Value| view.as_array().cloned().unwrap_or_default();
    let tasks = |view: &Value| -> Vec<Value> {
        let kept = rows(&view["journal"]["tasks"]).into_iter().map(|task| {
            let held = matches!(task["state"]["phase"].as_str(), Some("running" | "waiting"));
            let sorties: Vec<Value> = (rows(&task["sorties"]).into_iter())
                .filter(|_| held)
                .map(|s| json!([s["id"], s["owner"], s["recorded_at"]]))
                .collect();
            json!([
                task["id"],
                task["state"]["phase"],
                task["current_sortie"],
                sorties
            ])
        });
        kept.collect()
    };
    let routes = |view: &Value| -> Vec<Value> {
        let kept = rows(&view["threads"])
            .into_iter()
            .filter(|t| t["target"]["kind"] == "task" && !t["session"].is_null());
        kept.map(|t| json!([t["id"], t["session"], t["generation"], t["target"]]))
            .collect()
    };
    let unread = |view: &Value| -> std::collections::BTreeSet<String> {
        let held: Vec<Value> = rows(&full["journal"]["tasks"])
            .into_iter()
            .filter(|task| task["state"]["phase"] == "waiting")
            .flat_map(|task| {
                let owned = rows(&task["sorties"])
                    .iter()
                    .any(|s| s["id"] == task["current_sortie"] && s["owner"] == "worker-a");
                rows(&full["threads"]).into_iter().filter(move |t| {
                    owned && t["session"] == "worker-a" && t["target"]["id"] == task["id"]
                })
            })
            .map(|t| t["id"].clone())
            .collect();
        (rows(&view["comments"]).into_iter())
            .filter(|c| held.contains(&c["thread"]) && c["actor"] != "worker-a")
            .filter(|c| !rows(&c["acknowledged_by"]).iter().any(|s| s == "worker-a"))
            .filter_map(|c| c["thread"].as_str().map(str::to_owned))
            .collect()
    };
    assert_eq!(unread(&narrow), unread(&full));
    assert_eq!(tasks(&narrow), tasks(&full));
    assert_eq!(routes(&narrow), routes(&full));
    let select = read(w, "state?select=true");
    assert_eq!(narrow["selection"], select["selection"]);
    assert_eq!(narrow["rest"], select["rest"]);
    assert_eq!(narrow["own"]["tasks"], select["journal"]["tasks"]);
    assert_eq!(narrow["own"]["threads"], select["threads"]);
}

fn read(w: &Workspace, route: &str) -> Value {
    w.read("worker-a", route, &[])
}

#[derive(Clone, Copy)]
pub(super) enum Link {
    Whole,
    Normal,
    DropWriteReply,
}

pub(super) fn recorded(endpoint: &str, link: Link) -> (String, Arc<Mutex<Vec<String>>>) {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    let (authority, path) = endpoint
        .strip_prefix("http://")
        .and_then(|rest| rest.split_once('/'))
        .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let through = format!("http://{}/{path}", listener.local_addr().unwrap());
    let heads = Arc::new(Mutex::new(Vec::new()));
    let (server, kept) = (authority.to_owned(), heads.clone());
    std::thread::spawn(move || {
        for client in listener.incoming().flatten() {
            let drop_reply = matches!(link, Link::DropWriteReply) && {
                let mut first = [0];
                client.peek(&mut first).unwrap() == 1 && first[0] == b'P'
            };
            let (server, kept) = (TcpStream::connect(&server).unwrap(), kept.clone());
            let (mut from, mut to) = (client.try_clone().unwrap(), server.try_clone().unwrap());
            std::thread::spawn(move || {
                let mut bytes = [0; 8192];
                while let Ok(n @ 1..) = from.read(&mut bytes) {
                    let text = String::from_utf8_lossy(&bytes[..n]).to_ascii_lowercase();
                    if let Some(head) = text.strip_prefix("get ") {
                        kept.lock().unwrap().push(format!("GET {head}"));
                    }
                    let mut sent = bytes[..n].to_vec();
                    if matches!(link, Link::Whole)
                        && let Some(at) = text.find("?wake=true")
                    {
                        sent[at + 1..at + 5].copy_from_slice(b"wakx");
                    }
                    if to.write_all(&sent).is_err() {
                        break;
                    }
                }
            });
            let (mut from, mut to) = (server, client);
            std::thread::spawn(move || {
                if drop_reply {
                    let _ = from.read_exact(&mut [0]);
                    let _ = to.shutdown(std::net::Shutdown::Both);
                } else {
                    let _ = std::io::copy(&mut from, &mut to);
                }
            });
        }
    });
    (through, heads)
}
