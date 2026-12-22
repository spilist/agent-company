use super::*;
use std::{os::unix::fs::PermissionsExt, process::Command};

const HELD: usize = 8;

/// When each conversation was handed back.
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
        let (cli, began) = (bin.join("claude"), root.join("began"));
        let script = format!(
            "#!/bin/sh\ndate -u +%Y-%m-%dT%H:%M:%S.%3NZ > '{}'\n",
            began.display()
        );
        fs::write(&cli, script).unwrap();
        fs::set_permissions(&cli, fs::Permissions::from_mode(0o755)).unwrap();
        let wake = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["worker", "cron"])
            .arg(root.join("wake-state"))
            .arg(&w.endpoint)
            .arg(w.credential("worker-b"))
            .arg(&repo)
            .arg("claude")
            .env("AC_SLOTS", root.join("slots"))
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
            let began = fs::read_to_string(&began).unwrap();
            let before = returned
                .iter()
                .filter(|at| at.as_str() < began.trim())
                .count();
            assert_eq!(before, 5, "{returned:?} {began}");
        } else {
            assert_eq!(result["act"], "idle", "{result}");
            assert!(!began.exists());
        }
    }
}
