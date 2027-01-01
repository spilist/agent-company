use super::*;
use sha2::{Digest, Sha256};

#[test]
fn every_way_to_take_a_task_again_names_its_saved_commit_until_acceptance() {
    let w = Workspace::new();
    std::fs::write(w.directory.path().join("repositories.json"), "{}").unwrap();
    start(&w);
    company(&w, "standing-b", "worker-b");
    w.apply("wip", "commander", json!({"operation":"wip","limit":99,"reason":"Fixture"}));
    w.apply("worker-c", "commander", json!({"operation":"register","session":"worker-c","engine":"codex","provider_session":"native-c","label":"worker-c"}));
    w.issue_key("worker-c");
    let commit = |letter: &str| letter.repeat(40);
    for (n, (steps, saved)) in [
        ("wait c,answer", "c"),
        ("wait c,revise", "c"),
        ("wait c,assign,take,assign", "c"),
        ("wait c,assign,take,wait d,assign", "d"),
        ("report c,reject", "c"),
        ("report c,repair", "c"),
        ("wait c,report d,reject", "d"),
        ("report c,accept,revise", ""),
    ].into_iter().enumerate() {
        let opened = w.apply(&format!("task{n}"), "commander", json!({"operation":"open","title":"Task","body":"Do it","requirements":"1. Check it","session":null,"consumer":"commander"}));
        let task = opened["result"]["object"].as_str().unwrap();
        let source = w.show()["comments"][0]["source"].clone();
        w.apply(&format!("grant{n}"), "commander", json!({"operation":"grant","session":"worker-c","scope":{"kind":"target","key":format!("task:{task}")},"capabilities":["work"],"source":source,"reason":"This task"}));
        let assign = |to: &str| json!({"operation":"assign","thread":task,"generation":thread(&w, task)["generation"],"expected":w.basis_for(task),"session":to,"reason":"Fixture"});
        let judge = |verdict: &str, report: &str| json!({"operation":"assess","task":task,"expected":w.basis_for(task),"report":report,"verdict":verdict,"summary":"Judged","evidence":[{"reference":"fixture","observation":"Counterexample: Unchecked\nRuled out by the check"}]});
        w.apply(&format!("give{n}"), "worker-a", assign("worker-c"));
        let mut owner = "worker-c";
        let mut sortie = w.apply(&format!("take{n}"), owner, take(task, w.basis_for(task)))["result"]["key"].clone();
        let mut last = String::new();
        for (at, step) in steps.split(',').enumerate() {
            let key = format!("step{n}-{at}");
            let mut words = step.split(' ');
            let word = words.next().unwrap();
            let named = words.next().map(commit);
            match word {
                "wait" | "report" => {
                    let mut said = match word {
                        "wait" => wait(&w, task, &sortie, json!([]), false),
                        _ => report(&w, task, &sortie),
                    };
                    said["commit"] = json!(named);
                    w.apply(&key, owner, said);
                    last = format!("ws-{key}");
                }
                "answer" | "repair" => {
                    let digest = Sha256::digest(format!("{task}:{last}"));
                    let hex: String = digest.iter().take(16).map(|b| format!("{b:02x}")).collect();
                    let trigger = if word == "repair" { format!("repair-{hex}") } else { format!("{key}-said") };
                    w.apply(&trigger, "worker-a", json!({"operation":"comment","thread":task,"body":"Go on"}));
                    let mut back = assign("");
                    back["session"] = Value::Null;
                    back["resume_report"] = json!(last);
                    back["resume_trigger"] = json!(trigger);
                    if word == "repair" {
                        let mut other = back.clone();
                        other["resume_trigger"] = json!(format!("{key}-said"));
                        w.apply(&format!("{key}-said"), "worker-a", json!({"operation":"comment","thread":task,"body":"A note"}));
                        w.reject(&format!("{key}-note"), "worker-a", other);
                    }
                    w.apply(&key, "worker-a", back);
                    owner = "worker-b";
                }
                "assign" => {
                    w.apply(&key, "worker-a", assign("worker-b"));
                    owner = "worker-b";
                }
                "take" => sortie = w.apply(&key, owner, take(task, w.basis_for(task)))["result"]["key"].clone(),
                "accept" | "reject" => drop(w.apply(&key, "commander", judge(word, &last))),
                "revise" => drop(w.apply(&key, "commander", json!({"operation":"revise","task":task,"expected":w.basis_for(task),"title":"Again","requirements":"1. Check it","consumer":"commander","reason":"Fixture"}))),
                _ => unreachable!("{step}"),
            }
        }
        let view = w.show();
        let row = view["journal"]["tasks"].as_array().unwrap().iter().find(|t| t["id"] == task).unwrap();
        assert_eq!(row["continues"].as_str().unwrap_or_default(), if saved.is_empty() { String::new() } else { commit(saved) }, "{steps}");
        let taken = w.apply(&format!("again{n}"), owner, take(task, w.basis_for(task)));
        let says = taken["result"]["continues"].as_str().unwrap_or_default();
        let wanted = if saved.is_empty() { String::new() } else { format!("Continue from {}:", commit(saved)) };
        assert!(says.starts_with(&wanted) && says.is_empty() == saved.is_empty(), "{steps}: {taken}");
        assert_eq!(says.contains("even if absent on origin"), !saved.is_empty(), "{steps}");
        assert_eq!(
            says.contains("refs/heads") && says.contains("stale remote-tracking") && says.contains("git fetch --prune origin"),
            !saved.is_empty(),
            "{steps}"
        );
        assert!(!says.contains("merge-base"), "manual take must use the exact commit");
    }
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let stored = "SELECT count(*) FROM tasks WHERE json_type(document,'$.continues') IS NOT NULL";
    assert_eq!(db.query_row(stored, [], |r| r.get::<_, i64>(0)).unwrap(), 0, "an older record reads the same");
    let said = w.show()["comments"].to_string();
    assert!(said.contains(&format!("nobody checked that it includes saved commit {}", commit("c"))));
}
