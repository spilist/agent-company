//! A wait that names prerequisite tasks passes to exactly one member once they are accepted at
//! the revision the wait recorded, and nothing else (a comment, a read, an old revision, a
//! message-triggered restart) releases it. Modeled on the real pair in which
//! ws-main-1220-work-draft-transition waits for ws-main-1219-composer to be accepted.
use super::*;

pub(super) struct Pair {
    pub composer: String,
    pub draft: String,
    pub draft_sortie: Value,
    pub composer_sortie: Value,
}

fn expected(w: &Workspace, task: &str) -> Value {
    thread(w, task)["basis"]["task"]["expected"].clone()
}

fn take(task: &str, expected: Value) -> Value {
    json!({"operation":"take","task":task,"expected":expected})
}

pub(super) fn wait(
    w: &Workspace,
    task: &str,
    sortie: &Value,
    after: Value,
    uncertain: bool,
) -> Value {
    json!({"operation":"wait","task":task,"expected":expected(w, task),"sortie":sortie,
        "reason":"The draft client needs the composer's recovery code on main",
        "resume_when":"ws-main-1219-composer is accepted","uncertain":uncertain,"after":after})
}

fn standing(w: &Workspace, task: &str) -> String {
    w.show()["goals"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["work"].as_array().unwrap())
        .find(|row| row["task"] == task)
        .unwrap()["standing"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Two tasks of one goal, both taken by worker-a (main); worker-b judges them.
pub(super) fn pair(w: &Workspace) -> Pair {
    let main = start(w);
    let mission = w.apply("goal", "worker-a", interpret(w, &main))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut ids = Vec::new();
    for key in ["composer", "draft-transition"] {
        ids.push(
            w.apply(key, "worker-a", work(w, &main, &mission))["result"]["object"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
    }
    let (composer, draft) = (ids[0].clone(), ids[1].clone());
    let composer_sortie = w.apply(
        "take-composer",
        "worker-a",
        take(&composer, expected(w, &composer)),
    )["result"]["key"]
        .clone();
    let draft_sortie =
        w.apply("take-draft", "worker-a", take(&draft, expected(w, &draft)))["result"]["key"]
            .clone();
    Pair {
        composer,
        draft,
        draft_sortie,
        composer_sortie,
    }
}

pub(super) fn accept(w: &Workspace, task: &str, sortie: &Value, key: &str) {
    w.apply(&format!("{key}-judge"),"commander",json!({"operation":"grant","session":"worker-b","scope":{"kind":"target","key":format!("task:{task}")},"capabilities":["assess"],"source":w.show()["comments"][0]["source"],"reason":"The named consumer judges this task."}));
    w.apply(&format!("{key}-report"),"worker-a",json!({"operation":"report","task":task,"expected":expected(w,task),"sortie":sortie,"summary":"Recovery code delivered.","evidence":[{"reference":"fixture","observation":"Delivered."}]}));
    w.apply(&format!("{key}-accept"),"worker-b",json!({"operation":"assess","task":task,"expected":expected(w,task),"report":format!("ws-{key}-report"),"verdict":"accept","summary":"Accepted.","evidence":[{"reference":"fixture","observation":"Counterexample: The draft client lacks recovery code.\nRuled out by reading the delivered code."}]}));
}

/// One cron wake of `actor` with no agent CLI installed: it reports how much it found ready
/// (ready work and released waits) without starting anything.
fn wake(w: &Workspace, actor: &str) -> Value {
    let root = w.directory.path();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "cron"])
        .arg(root.join(format!("wake-{actor}")))
        .arg(&w.endpoint)
        .arg(w.credential(actor))
        .arg(root)
        .arg("claude")
        .env("AC_SLOTS", root.join("slots"))
        .env("AC_SLOT_COUNT", "1")
        .env("PATH", "/nonexistent")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn company(w: &Workspace, key: &str, session: &str) {
    w.apply(key,"commander",json!({"operation":"grant","session":session,"scope":{"kind":"company"},"capabilities":["work"],"source":w.show()["comments"][0]["source"],"reason":"Standing member may take ready work."}));
}

#[test]
fn a_released_wait_passes_to_exactly_one_member_and_nothing_else_releases_it() {
    let w = Workspace::new();
    let p = pair(&w);
    let (composer, draft) = (p.composer.as_str(), p.draft.as_str());
    // A wait cannot declare a release it could never reach.
    w.reject(
        "uncertain-after",
        "worker-a",
        wait(&w, draft, &p.draft_sortie, json!([composer]), true),
    );
    w.reject(
        "self-after",
        "worker-a",
        wait(&w, draft, &p.draft_sortie, json!([draft]), false),
    );
    w.reject(
        "missing-after",
        "worker-a",
        wait(&w, draft, &p.draft_sortie, json!(["no-such-task"]), false),
    );
    w.apply(
        "draft-wait",
        "worker-a",
        wait(&w, draft, &p.draft_sortie, json!([composer]), false),
    );
    let view = w.show();
    let recorded = &view["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == draft)
        .unwrap()["reports"][0]["after"];
    assert_eq!(recorded, &json!([{"task":composer,"revision":1}]));
    // The two waits would hold each other forever.
    w.reject(
        "cycle",
        "worker-a",
        wait(&w, composer, &p.composer_sortie, json!([draft]), false),
    );
    assert_eq!(
        standing(&w, draft),
        format!("Waits for {composer} · Running")
    );

    company(&w, "standing-b", "worker-b");
    w.apply("register-c","commander",json!({"operation":"register","session":"worker-c","engine":"codex","provider_session":"fixture-worker-c","label":"worker-c"}));
    assert!(
        std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg("worker-c")
            .status()
            .unwrap()
            .success()
    );
    w.apply("draft-only-c","commander",json!({"operation":"grant","session":"worker-c","scope":{"kind":"target","key":format!("task:{draft}")},"capabilities":["work"],"source":w.show()["comments"][0]["source"],"reason":"Approved for this one task."}));
    let held = expected(&w, draft);
    w.reject("early-take", "worker-b", take(draft, held.clone()));
    // An unrelated comment and its read release nothing, and cannot restart the wait either.
    w.apply(
        "unrelated",
        "commander",
        json!({"operation":"comment","thread":draft,"body":"Unrelated note"}),
    );
    let note = w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "unrelated")
        .unwrap()
        .clone();
    w.apply("read-note", "worker-b", json!({"operation":"acknowledge","thread":draft,"comment":"unrelated","digest":note["source"]["snapshot"]}));
    w.reject("comment-take", "worker-b", take(draft, held.clone()));
    let restart = json!({"operation":"assign","thread":draft,"generation":thread(&w,draft)["generation"],"expected":held,"session":"worker-b","reason":"Resume after answer","resume_report":"ws-draft-wait","resume_trigger":"unrelated"});
    w.reject("comment-restart", "worker-a", restart);

    accept(&w, composer, &p.composer_sortie, "composer-done");
    assert_eq!(
        standing(&w, draft),
        "Prerequisites accepted · any member resumes it"
    );
    // A session whose grant names only this task, while main holds the route, cannot take it.
    w.reject("draft-only-take", "worker-c", take(draft, held.clone()));
    // Nor through an empty route, which ordinary ready work would treat as anyone's.
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let route: (Option<String>, Option<String>) = db
        .query_row(
            "SELECT session,route_role FROM workspace_threads WHERE id=?1",
            [draft],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    db.execute(
        "UPDATE workspace_threads SET session=NULL,route_role=NULL WHERE id=?1",
        [draft],
    )
    .unwrap();
    w.reject("unrouted-take", "worker-c", take(draft, held.clone()));
    db.execute(
        "UPDATE workspace_threads SET session=?2,route_role=?3 WHERE id=?1",
        rusqlite::params![draft, route.0, route.1],
    )
    .unwrap();
    // An open question about the waiting task is a decision the take must not skip.
    w.apply("ask", "worker-a", question(&w, draft, "commander"));
    w.reject("undecided-take", "worker-b", take(draft, held.clone()));
    w.apply("decide","commander",json!({"operation":"answer","thread":draft,"question":"ask","basis":thread(&w,draft)["basis"],"body":"Whole first use"}));

    let won = w.apply("resume-b", "worker-b", take(draft, held.clone()));
    w.reject("resume-a", "worker-a", take(draft, held.clone()));
    assert_eq!(w.apply("resume-b", "worker-b", take(draft, held)), won);
    assert_eq!(thread(&w, draft)["session"], "worker-b");
    let resumed = expected(&w, draft);
    assert_eq!(resumed["generation"], 2);
    // The old sortie can no longer report.
    w.reject("stale-report","worker-a",json!({"operation":"report","task":draft,"expected":resumed,"sortie":p.draft_sortie,"summary":"Late","evidence":[{"reference":"fixture","observation":"Late"}]}));
    w.apply("resumed-report","worker-b",json!({"operation":"report","task":draft,"expected":resumed,"sortie":won["result"]["key"],"summary":"Draft client done","evidence":[{"reference":"fixture","observation":"Done"}]}));
}

#[test]
fn a_prerequisite_revised_after_the_wait_holds_it_for_main() {
    let w = Workspace::new();
    let p = pair(&w);
    let (composer, draft) = (p.composer.as_str(), p.draft.as_str());
    w.apply(
        "draft-wait",
        "worker-a",
        wait(&w, draft, &p.draft_sortie, json!([composer]), false),
    );
    company(&w, "standing-b", "worker-b");
    w.apply("revise-composer","worker-a",json!({"operation":"revise","task":composer,"expected":expected(&w,composer),"title":"Composer without recovery","requirements":"Ship the composer without draft recovery.","consumer":"worker-b","reason":"Scope changed"}));
    let retaken = w.apply(
        "retake-composer",
        "worker-a",
        take(composer, expected(&w, composer)),
    )["result"]["key"]
        .clone();
    accept(&w, composer, &retaken, "composer-v2");
    assert_eq!(
        standing(&w, draft),
        format!("{composer} revised since the wait · main decides").replacen(
            &composer[..1],
            &composer[..1].to_uppercase(),
            1
        )
    );
    w.reject("revised-take", "worker-b", take(draft, expected(&w, draft)));
    assert_eq!(wake(&w, "worker-b")["ready"], 0);
}

#[test]
fn restart_and_acceptance_in_either_order_resume_the_wait_once() {
    for accepted_first in [false, true] {
        let mut w = Workspace::new();
        let p = pair(&w);
        let (composer, draft) = (p.composer.clone(), p.draft.clone());
        company(&w, "standing-b", "worker-b");
        if accepted_first {
            accept(&w, &composer, &p.composer_sortie, "composer-done");
        }
        w.apply(
            "draft-wait",
            "worker-a",
            wait(&w, &draft, &p.draft_sortie, json!([composer]), false),
        );
        w.stop();
        w.start();
        if !accepted_first {
            w.reject(
                "before-acceptance",
                "worker-b",
                take(&draft, expected(&w, &draft)),
            );
            assert_eq!(wake(&w, "worker-b")["ready"], 0);
            accept(&w, &composer, &p.composer_sortie, "composer-done");
        }
        // A member's timer finds the released wait as ready work.
        let found = wake(&w, "worker-b");
        assert_eq!(
            (found["act"].as_str(), found["ready"].as_u64()),
            (Some("no_cli"), Some(1)),
            "{found}"
        );
        let basis = expected(&w, &draft);
        w.apply("first", "worker-b", take(&draft, basis.clone()));
        w.reject("second", "worker-a", take(&draft, basis));
        assert_eq!(wake(&w, "worker-a")["ready"], 0);
        let task = w.show()["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == draft)
            .unwrap()
            .clone();
        assert_eq!(
            task["sorties"].as_array().unwrap().len(),
            2,
            "accepted_first={accepted_first}"
        );
        assert_eq!(task["state"]["phase"], "running");
    }
}
