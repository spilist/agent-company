use super::*;
use sha2::{Digest, Sha256};

#[test]
fn every_way_to_take_a_task_again_names_its_saved_commit_until_acceptance() {
    let w = Workspace::new();
    start(&w);
    company(&w, "standing-b", "worker-b");
    w.apply("wip", "commander", json!({"operation":"wip","limit":99,"reason":"Fixture"}));
    w.apply("worker-c", "commander", json!({"operation":"register","session":"worker-c","engine":"codex","provider_session":"native-c","label":"worker-c"}));
    let key = std::process::Command::new(env!("CARGO_BIN_EXE_ac")).args(["workspace", "key"]).arg(&w.store).arg("worker-c").output();
    assert!(key.unwrap().status.success());
    let commit = |letter: &str| letter.repeat(40);
    for (n, (steps, saved)) in [
        ("wait c after,release", "c"),
        ("release,wait c after", "c"),
        ("wait c,answer", "c"),
        ("wait c,wait,answer", "c"),
        ("wait c,assign", "c"),
        ("wait c,revise", "c"),
        ("wait c,goal", "c"),
        ("wait c,cancel,revise", "c"),
        ("wait c,revoke,assign", "c"),
        ("wait c,assign,take,assign", "c"),
        ("wait c,report,reject", "c"),
        ("report c,reject", "c"),
        ("report c,repair", "c"),
        ("report c,assign", "c"),
        ("wait c,report d,reject", "d"),
        ("wait c,assign,take,wait d,assign", "d"),
        ("report c,accept,revise", ""),
        ("wait c,report,accept,revise", ""),
        ("wait c,report d,accept,revise", ""),
    ].into_iter().enumerate() {
        let open = |name: &str| {
            let opened = w.apply(&format!("{name}{n}"), "commander", json!({"operation":"open","title":name,"body":"Do it","requirements":"1. Check it","session":null,"consumer":"commander"}));
            opened["result"]["object"].as_str().unwrap().to_owned()
        };
        let (task, first) = (open("task"), open("first"));
        let (task, first) = (task.as_str(), first.as_str());
        let source = w.show()["comments"][0]["source"].clone();
        w.apply(&format!("grant{n}"), "commander", json!({"operation":"grant","session":"worker-c","scope":{"kind":"target","key":format!("task:{task}")},"capabilities":["work"],"source":source,"reason":"This task"}));
        let assign = |to: &str| json!({"operation":"assign","thread":task,"generation":thread(&w, task)["generation"],"expected":expected(&w, task),"session":to,"reason":"Fixture"});
        let judge = |task: &str, verdict: &str, report: &str| json!({"operation":"assess","task":task,"expected":expected(&w, task),"report":report,"verdict":verdict,"summary":"Judged","evidence":[{"reference":"fixture","observation":"Counterexample: Unchecked\nRuled out by the check"}]});
        w.apply(&format!("give{n}"), "worker-a", assign("worker-c"));
        let mut owner = "worker-c";
        let mut sortie = w.apply(&format!("take{n}"), owner, take(task, expected(&w, task)))["result"]["key"].clone();
        let mut last = String::new();
        for (at, step) in steps.split(',').enumerate() {
            let key = format!("step{n}-{at}");
            let mut words = step.split(' ');
            let word = words.next().unwrap();
            let named = words.next().map(commit);
            match word {
                "wait" | "report" => {
                    let after = if step.ends_with("after") { json!([first]) } else { json!([]) };
                    let mut said = match word {
                        "wait" => wait(&w, task, &sortie, after, false),
                        _ => report(&w, task, &sortie),
                    };
                    said["commit"] = json!(named);
                    w.apply(&key, owner, said);
                    last = format!("ws-{key}");
                }
                "release" => {
                    w.apply(&format!("{key}-first"), "worker-a", take(first, expected(&w, first)));
                    w.apply(&format!("{key}-again"), "worker-a", json!({"operation":"assign","thread":first,"generation":thread(&w, first)["generation"],"expected":expected(&w, first),"session":"worker-a","reason":"The same member starts again"}));
                    let waits = at > 0;
                    if waits {
                        assert_eq!(standing(&w, task), format!("Waits for {first} · Ready"));
                        w.reject(&format!("{key}-early"), "worker-b", take(task, expected(&w, task)));
                    }
                    let done = w.apply(&format!("{key}-take"), "worker-a", take(first, expected(&w, first)));
                    w.apply(&format!("{key}-report"), "worker-a", report(&w, first, &done["result"]["key"]));
                    w.apply(&key, "commander", judge(first, "accept", &format!("ws-{key}-report")));
                    assert!(!waits || standing(&w, task) == "Prerequisites accepted · any member resumes it");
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
                "take" => sortie = w.apply(&key, owner, take(task, expected(&w, task)))["result"]["key"].clone(),
                "accept" | "reject" => drop(w.apply(&key, "commander", judge(task, word, &last))),
                "revoke" => drop(w.apply(&key, "commander", json!({"operation":"revoke","grant":format!("grant{n}"),"reason":"The session is gone"}))),
                "cancel" => drop(w.apply(&key, "commander", json!({"operation":"cancel","task":task,"expected":expected(&w, task),"reason":"Fixture"}))),
                "revise" => drop(w.apply(&key, "commander", json!({"operation":"revise","task":task,"expected":expected(&w, task),"title":"Again","requirements":"1. Check it","consumer":"commander","reason":"Fixture"}))),
                _ => {
                    let mut goal = interpret(&w, task);
                    let view = w.show();
                    let row = view["journal"]["tasks"].as_array().unwrap().iter().find(|t| t["id"] == task).unwrap().clone();
                    goal["mission"] = row["mission"].clone();
                    goal["mission_revision"] = json!(1);
                    w.apply(&key, "worker-a", goal);
                }
            }
        }
        if steps.contains("release") {
            owner = "worker-b";
        }
        let taken = w.apply(&format!("again{n}"), owner, take(task, expected(&w, task)));
        let says = taken["result"]["continues"].as_str().unwrap_or_default();
        let wanted = if saved.is_empty() { String::new() } else { format!("Continue from {}:", commit(saved)) };
        assert!(says.starts_with(&wanted) && says.is_empty() == saved.is_empty(), "{steps}: {taken}");
    }
    let said = w.show()["comments"].to_string();
    assert!(said.contains(&format!("nobody checked that it includes saved commit {}", commit("c"))));
}
