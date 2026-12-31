use super::*;
use ac_agents::file_lock::FileLock;

#[test]
fn main_can_accept_an_unavailable_capture_whose_private_output_stays_on_the_host() {
    let (mut q, commits) = Queue::single(&["manual", "second+web/second"], "none");
    let lane = q.publish("second", &commits[0], 7);
    q.judge(&lane, "pass");
    screen::photos_and_link(&q.root);
    fs::write(q.root.join("output-mode"), "partial-after-cleanup-failure").unwrap();
    let (merge, _) = q.merge_of(&lane);
    let photographed = format!("+{merge}:refs/pull/7/merge");
    git(&q.repo, &["push", "-q", "origin", &photographed]);
    q.verify(&lane);
    let private = "later browser unavailable";
    let kept = "Screen browser failed; raw output stays on this host as host-output-";
    let standing = |ready: bool| {
        q.wait("landing check", || {
            q.exists(&format!("SELECT 1 FROM landing_checks WHERE report='ws-second-report' AND json_extract(snapshot,'$.ready')={ready} AND json_extract(snapshot,'$.screens.outcome')='capture unavailable'"))
        });
        let view = q.w.show();
        assert!(!view.to_string().contains(private), "{view}");
        let mut goals = view["goals"].as_array().unwrap().iter();
        let work = goals.find_map(|goal| {
            let mut work = goal["work"].as_array().unwrap().iter();
            work.find(|work| work["task"] == lane.task())
        });
        let standing = work.unwrap()["standing"].as_str().unwrap();
        assert!(
            standing.contains(&format!("screen unavailable: {kept}")),
            "{standing}"
        );
    };
    standing(false);
    q.untouched();
    screen::restore_partial_cleanup(&q.repo);
    let ask = |key: &str, command: Value| q.w.apply(key, "worker-b", command);
    let basis = &crate::conversation::thread(&q.w, &lane.task())["basis"];
    let install = format!("Install {}", lane.head);
    let passes = fs::File::open(q.w.store.join("landing.lock")).unwrap();
    let passes = FileLock::wait(passes).unwrap();
    let asked = ask(
        "accept",
        json!({"operation":"question","thread":lane.task(),"basis":basis,
        "body":"Install with the recorded screen failure?","grounds":"Only the capture environment failed.",
        "options":[install,"Hold"],"respondent":"worker-b","affects":[],"supersedes":null}),
    );
    ask(
        "accept-answer",
        json!({"operation":"answer","question":"accept","thread":lane.task(),
        "basis":asked["result"]["response_basis"],"body":install}),
    );
    drop(passes);
    q.wait("merge request", || q.sent().is_some());
    assert_eq!(q.sent().unwrap(), lane.head);
    let hold = fs::read_to_string(q.repo.join(".git/ac-landing-pending")).unwrap();
    assert!(hold.contains(kept) && !hold.contains(private), "{hold}");
    q.merged(&lane);
    q.installed();
    let receipt = format!(
        "SELECT 1 FROM workspace_comments WHERE instr(body,'Installed {}') AND instr(body,'capture unavailable') AND instr(body,'{kept}')",
        q.base
    );
    q.wait("receipt", || q.exists(&receipt));
    assert!(!q.exists(&format!(
        "SELECT 1 FROM workspace_requests WHERE instr(request,'{private}')"
    )));
}

#[test]
fn the_fifth_queued_report_of_a_goal_names_its_judge_not_its_reporter() {
    let (mut w, _) = arrival::setup_with(&["first"], true, "none");
    let repo = w.directory.path().join("builtin-checkout");
    let task_of = |view: &Value, id: &str| -> Value {
        let mut tasks = view["journal"]["tasks"].as_array().unwrap().iter();
        tasks.find(|t| t["id"] == id).unwrap().clone()
    };
    let mission = task_of(&w.show(), "ws-first-task")["mission"].clone();
    let mut last = String::new();
    for n in 2..=5 {
        let view = w.show();
        let mut threads = view["threads"].as_array().unwrap().iter();
        let basis = threads.find(|t| t["id"] == "ws-first-task").unwrap()["basis"].clone();
        let made = w.apply(&format!("make-{n}"), "commander", json!({"operation":"work","thread":"ws-first-task","basis":basis,"mission":mission,"mission_revision":1,"title":format!("Queued {n}"),"requirements":"Land the change","consumer":"commander","session":"worker-a"}));
        last = made["result"]["object"].as_str().unwrap().to_owned();
        w.apply(
            &format!("take-{n}"),
            "worker-a",
            json!({"operation":"take","task":last,"expected":w.basis_for(&last)}),
        );
        let commit = git(
            &repo,
            &["commit-tree", "main^{tree}", "-p", "main", "-m", &last],
        );
        w.apply(&format!("report-{n}"), "worker-a", json!({"operation":"report","task":last,"expected":w.basis_for(&last),"sortie":format!("ws-take-{n}"),"summary":"Done","commit":commit,"gate":{"status":"pass","observation":"Verified locally"},"evidence":[{"reference":"ac:queue","observation":"routine"}]}));
    }
    let of = |rows: &Value| {
        let mut rows = rows.as_array().unwrap().iter();
        rows.find(|r| r["task"] == last)
            .cloned()
            .unwrap_or_default()
    };
    wait(w.directory.path(), "the fifth report in the queue", || {
        of(&w.show()["home"]["blocked"])["state"] == "queued"
    });
    let view = w.show();
    let reports = task_of(&view, &last)["reports"].clone();
    assert_eq!(reports[0]["actor"], "worker-a");
    let mut goals = view["goals"].as_array().unwrap().iter();
    let goal = goals.find(|g| g["mission"] == mission).unwrap();
    assert_eq!(goal["pulse"]["turns"].as_array().unwrap().len(), 4);
    assert!(of(&goal["pulse"]["turns"]).is_null(), "{goal}");
    assert_eq!(of(&goal["work"])["queued"], true);
    assert_eq!(of(&goal["work"])["holder"]["who"], "commander");
    assert_eq!(of(&view["home"]["blocked"])["who"], "commander");
    w.stop();
}

fn external_verdict(verdict: &str, verdict_first: bool) -> (Queue, Lane) {
    let (mut q, commits) = Queue::single(&["manual", "first"], "none");
    let db = rusqlite::Connection::open(q.w.store.join("journal.sqlite3")).unwrap();
    q.w.stop();
    db.execute(
        "UPDATE workspace_requests SET receipt=json_set(receipt,'$.recorded_at',strftime('%Y-%m-%dT%H:%M:%fZ','now','-21 minutes')) WHERE json_extract(receipt,'$.actor')='worker-b' OR (json_extract(request,'$.command.operation')='bind' AND json_extract(request,'$.command.session')='worker-b')",
        [],
    )
    .unwrap();
    q.w.start();
    let first = q.integration("first", &commits[0], 7);
    let at = "2026-01-01T00:00:00Z";
    let mut review = first.ready();
    review["body"] = if verdict_first {
        json!(format!(
            "Reviewed head: {}\n{verdict}\nBase: {}\n\nMissing lock.",
            first.head, first.base
        ))
    } else {
        json!(format!("{}\n{verdict}", review["body"].as_str().unwrap()))
    };
    review["performed_via_github_app"] = json!({"id":1_144_995});
    review["created_at"] = json!(at);
    review["updated_at"] = json!(at);
    for channel in ["reviews", "inline"] {
        q.save(channel, &json!([]));
    }
    q.save("pr", &first.pr);
    q.ci(&first, "in_progress", Value::Null);
    q.expose(&first, &json!([review]));
    let evidence = crate::success(
        std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["worker", "review", "7", &first.head])
            .current_dir(&q.repo)
            .env_clear()
            .env("PATH", q.root.join("builtin-bin"))
            .env("HOME", &q.root)
            .env("SERIAL_FIXTURE", &q.root)
            .output()
            .unwrap(),
    );
    assert_eq!(
        evidence["reference"],
        "https://github.com/spilist/agent-company/pull/7#issuecomment-12"
    );
    let observed = evidence["observation"].as_str().unwrap();
    assert!(observed.starts_with(&format!(
        "Reviewed head: {}, Base: {},",
        first.head, first.base
    )));
    assert!(observed.ends_with(verdict));
    (q, first)
}

#[test]
fn an_external_verdict_lands_or_repairs_a_routine_report_for_a_silent_main() {
    for verdict_first in [false, true] {
        let (q, first) = external_verdict("Verdict: changes", verdict_first);
        q.repaired(&first, "External review concluded Verdict: changes");
        q.untouched();
        assert_eq!(q.lines("cancelled"), [first.run.to_string()]);
        let (mut q, first) = external_verdict("Verdict: merge", verdict_first);
        q.untouched();
        q.verify(&first);
        q.wait("stand-in merge requested", || q.sent().is_some());
        helpers::main_posts(&q.w, "main-after-merge");
        q.merged(&first);
        q.installed();
    }
}
