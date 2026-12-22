use super::*;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;
use std::sync::{Arc, Mutex};

#[cfg(target_os = "linux")]
#[test]
fn a_wake_chooses_the_same_work_from_the_narrow_board_as_from_the_whole_one() {
    for whole in [false, true] {
        let w = Workspace::new();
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
            json!({"operation":"wait","task":"ws-request-task","expected":w.basis(),"sortie":"ws-pickup","uncertain":false,"reason":"A fixture question","resume_when":"Answered"}),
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
        let ready = open("ready");

        let root = w.directory.path();
        let repo = root.join("project");
        fs::create_dir(&repo).unwrap();
        let git = |args: &[&str]| {
            let identity = ["-c", "user.name=T", "-c", "user.email=fixture"];
            let mut git = Command::new("git");
            git.arg("-C").arg(&repo).args(identity).args(args);
            assert!(git.status().unwrap().success());
        };
        git(&["init", "--quiet"]);
        git(&["commit", "--quiet", "--allow-empty", "-m", "fixture"]);
        let bin = root.join("bin");
        fs::create_dir(&bin).unwrap();
        let cli = bin.join("claude");
        fs::write(&cli, crate::delivery::worker::AGENT).unwrap();
        fs::set_permissions(&cli, fs::Permissions::from_mode(0o755)).unwrap();
        let (endpoint, reads) = recorded(&w.endpoint, whole);
        let output = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["worker", "cron"])
            .arg(root.join("wake-state"))
            .arg(&endpoint)
            .arg(w.credential("worker-a"))
            .arg(&repo)
            .arg("claude")
            .env("AC_SLOTS", root.join("slots"))
            .env("AC_SLOT_COUNT", "1")
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let tree = root.join("slots/1/tree");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !tree.join("seen").exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
        let prompt = fs::read_to_string(tree.join("seen")).unwrap();
        fs::write(tree.join("go"), "").unwrap();
        let output = output.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(result["act"], "ran", "{result}");
        assert_eq!(result["ready"], 1, "{result}");
        assert_eq!(result["unread"], json!([]), "{result}");
        let stopped =
            "continue the stopped task ws-request-task with its existing sortie ws-pickup";
        assert!(prompt.contains(stopped), "{prompt}");
        assert!(
            prompt.contains(&format!("Ready now (1): {ready}.")),
            "{prompt}"
        );
        assert_ne!(thread(&w, &finished)["session"], "worker-a");
        assert!(!reads.lock().unwrap().is_empty());
    }
}

pub(super) fn recorded(endpoint: &str, whole: bool) -> (String, Arc<Mutex<Vec<String>>>) {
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
                    if whole && let Some(at) = text.find("ac-view: look") {
                        sent[at + 9..at + 13].copy_from_slice(b"full");
                    }
                    if to.write_all(&sent).is_err() {
                        break;
                    }
                }
            });
            let (mut from, mut to) = (server, client);
            std::thread::spawn(move || std::io::copy(&mut from, &mut to));
        }
    });
    (through, heads)
}
