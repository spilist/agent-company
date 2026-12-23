use super::*;

pub(super) fn deliver(
    w: &mut Workspace,
    repo: &std::path::Path,
    name: &str,
    from: &str,
    files: &[&str],
) -> String {
    let macos_scope = include_str!("../../../../../../tools/verification_scope.txt").trim();
    let git = |args: &[&str]| run(repo, args);
    let tree = repo.with_file_name(format!("deliver-{name}"));
    let path = tree.to_str().unwrap();
    git(&["worktree", "add", "-qb", name, path, from]);
    for &file in files {
        fs::write(tree.join(file), name).unwrap();
        run(&tree, &["add", file]);
    }
    run(&tree, &["commit", "-qm", name]);
    let commit = run(&tree, &["rev-parse", "HEAD"]);
    git(&["worktree", "remove", path]);
    let task = if name == "manual" {
        "ws-request-task".to_owned()
    } else {
        let repository = (name == "foreign").then_some(name);
        if repository.is_some() {
            w.apply("foreign-repo","commander",json!({"operation":"repository","slug":name,"remote":"https://github.com/other/repo.git","reason":"Fixture"}));
        }
        w.apply(name,"commander",json!({"operation":"open","title":name,"body":"Queue fixture","requirements":"Land the change","session":"worker-a","consumer":"commander","repository":repository}));
        format!("ws-{name}-task")
    };
    w.apply(
        &format!("{name}-take"),
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis_for(&task)}),
    );
    let marker = if name == "manual" {
        "fixture"
    } else {
        "ac:queue"
    };
    let mode = if name.starts_with("decision") {
        "decision"
    } else {
        "routine"
    };
    w.apply(
        &format!("{name}-report"),
        "worker-a",
        json!({"operation":"report","task":task,"expected":w.basis_for(&task),
        "sortie":format!("ws-{name}-take"),"summary":"Done","commit":commit,
        "gate":{"status":"pass","observation":if name=="first" {macos_scope} else {"Verified locally"}},
        "evidence":[{"reference":marker,"observation":mode}]}),
    );
    commit
}

fn arrival_passed(w: &Workspace, name: &str, base: &str) {
    let report = format!("ws-{name}-report");
    wait(w.directory.path(), "arrival review off the lane", || {
        fs::read_dir(&w.store).unwrap().any(|entry| {
            let path = entry.unwrap().path();
            path.extension().is_some_and(|kind| kind == "json")
                && fs::read(path)
                    .ok()
                    .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
                    .is_some_and(|row| {
                        row["report"] == report && row["base"] == base && row["verdict"] == "pass"
                    })
        })
    });
}

fn reviewed_off_lane(w: &mut Workspace) {
    let root = w.directory.path().canonicalize().unwrap();
    let repo = root.join("builtin-checkout");
    let posts = fs::read(root.join("created")).unwrap();
    w.stop();
    fs::remove_file(root.join("arrival-fixture")).unwrap();
    w.start();
    deliver(w, &repo, "blocked", "main", &["reject-arrival", "caller"]);
    deliver(w, &repo, "clash", "main^", &["clash"]);
    deliver(w, &repo, "clean", "main", &["clean"]);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let exists = |sql: String| db.prepare(&sql).unwrap().exists([]).unwrap();
    for (name, cause) in [
        ("blocked", "retry loses the marker"),
        ("clash", "conflicts with main"),
    ] {
        wait(&root, "repair off the lane", || {
            exists(format!(
                "SELECT 1 FROM landing_progress WHERE report='ws-{name}-report' AND status='retry'"
            )) && exists(format!(
                "SELECT 1 FROM workspace_comments WHERE thread='ws-{name}-task' AND id GLOB 'repair-*' AND instr(body,'{cause}')"
            ))
        });
    }
    arrival_passed(w, "clean", &run(&repo, &["rev-parse", "main"]));
    assert_eq!(fs::read(root.join("created")).unwrap(), posts);
}

pub(super) fn setup(names: &[&str]) -> (Workspace, Vec<String>) {
    setup_with(names, false, "none")
}

pub(super) fn setup_with(names: &[&str], lanes: bool, arrival: &str) -> (Workspace, Vec<String>) {
    let mut w = workspace();
    let root = w.directory.path().canonicalize().unwrap();
    let repo = root.join("builtin-checkout");
    arrival::setup(&root, &repo);
    let git = |args: &[&str]| run(&repo, args);
    let mut reports = Vec::new();
    w.apply(
        "six-goals",
        "commander",
        json!({"operation":"wip","limit":6,"reason":"Exercise six independent reports"}),
    );
    fs::write(repo.join("clash"), "main").unwrap();
    git(&["add", "clash"]);
    git(&["commit", "-qm", "clash"]);
    git(&["push", "-q", "origin", "main"]);
    for &name in names {
        let (name, file) = name.split_once('+').unwrap_or((name, name));
        let file = if file == "second" && !lanes {
            "web/second"
        } else {
            file
        };
        let commit = deliver(&mut w, &repo, name, "main", &[file]);
        if name != "manual" {
            reports.push(commit);
        }
    }
    let save = |file: &str, data: Value| {
        let tmp = root.join("staging");
        fs::write(&tmp, data.to_string()).unwrap();
        fs::rename(tmp, root.join(file)).unwrap();
    };
    save("repositories.json", json!({"ac":repo}));
    fs::write(root.join("arrival-fixture"), arrival).unwrap();
    fs::write(
        root.join("state-home"),
        root.join("state").to_str().unwrap(),
    )
    .unwrap();
    fs::write(root.join("builtin-landing"), "").unwrap();
    if lanes {
        fs::create_dir(root.join("lanes")).unwrap();
    }
    w.stop();
    w.start();
    (w, reports)
}

#[test]
fn review_wait_survives_restart_and_sends_next_report_to_repair() {
    exercise("wait");
}

#[test]
fn a_decision_on_a_newer_reply_wakes_the_parked_review() {
    exercise("fresh");
}

#[test]
fn other_reports_are_reviewed_while_one_holds_the_publication_lane() {
    exercise("off-lane");
}

#[test]
fn cancelled_confirmed_publication_frees_the_lane_after_restart() {
    exercise("cancel");
}

#[test]
fn main_moving_past_a_confirmed_publication_frees_the_lane_after_restart() {
    exercise("moved");
}

fn updated(root: &std::path::Path, prior: &Value) -> Value {
    use sha2::{Digest, Sha256};
    let items: Vec<Value> =
        serde_json::from_slice(&fs::read(root.join("comments")).unwrap()).unwrap();
    let records: Vec<Value> = items
        .iter()
        .map(|c| json!([c["id"], c["user"]["login"], c["updated_at"], c["body"]]))
        .collect();
    let digest: String = Sha256::digest(serde_json::to_vec(&records).unwrap())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let mut fresh = prior.clone();
    let text = prior["observation"].as_str().unwrap();
    let (read, _) = text.split_once("discussion SHA256 ").unwrap();
    fresh["observation"] = json!(format!("{read}discussion SHA256 {digest}"));
    assert_ne!(fresh, *prior);
    fresh
}

fn scans(root: &std::path::Path, db: &rusqlite::Connection) {
    for _ in 0..2 {
        db.execute(
            "INSERT INTO landing_progress(task,report,status) VALUES('obsolete','old','active')",
            [],
        )
        .unwrap();
        wait(root, "queue scan", || {
            !db.prepare("SELECT 1 FROM landing_progress WHERE task='obsolete'")
                .unwrap()
                .exists([])
                .unwrap()
        });
    }
}

fn exercise(mode: &str) {
    let (mut w, reports) = setup_with(&["manual", "first"], false, "");
    let root = w.directory.path().canonicalize().unwrap();
    let repo = root.join("builtin-checkout");
    let git = |args: &[&str]| run(&repo, args);
    let base = git(&["rev-parse", "main"]);
    let save = |name: &str, v: Value| {
        fs::write(root.join("tmp"), v.to_string()).unwrap();
        fs::rename(root.join("tmp"), root.join(name)).unwrap();
    };
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let exists = |sql: &str| db.prepare(sql).unwrap().exists([]).unwrap();
    let posts = || {
        serde_json::Deserializer::from_slice(&fs::read(root.join("created")).unwrap_or_default())
            .into_iter::<Value>()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    };
    let sent = root.join("sent");
    let hold = repo.join(".git/ac-landing-pending");
    let published = |i: usize, on: &str, commit: &str, number: usize| {
        wait(&root, "published", || posts().len() > i);
        assert_eq!(posts().len(), i + 1);
        let branch = posts()[i]["head"].as_str().unwrap().to_string();
        let head = git(&["rev-parse", &format!("origin/{branch}")]);
        assert_eq!(
            git(&["show", "-s", "--format=%P", &head]),
            format!("{on} {commit}")
        );
        let owner = json!({"full_name":"spilist/agent-company"});
        json!({"number":number,"node_id":format!("pr-{i}"),"state":"open","mergeable":true,"draft":false,
            "head":{"ref":branch,"sha":head,"repo":owner},"base":{"ref":"main","sha":on,"repo":owner},
            "changed_files":1,"user":{"login":"worker"}})
    };
    let expose = |pr: &Value, file: &str, changed: bool| {
        let head = pr["head"]["sha"].as_str().unwrap();
        let base = pr["base"]["sha"].as_str().unwrap();
        save("pr", pr.clone());
        save("files", json!([{"filename":file,"status":"added"}]));
        let mut comments = json!([{"id":12,"user":{"login":"spilist"},
            "body":format!("Independent review · Ready\nReviewed head: {head}\nBase: {base}\n\nNo blockers.")}]);
        if changed {
            comments
                .as_array_mut()
                .unwrap()
                .push(json!({"id":13,"user":{"login":"worker"},"body":"New evidence"}));
        }
        save("comments", comments);
        helpers::running(save, head, pr, "in_progress");
        save(pr["head"]["ref"].as_str().unwrap(), pr.clone());
    };
    let verify = |pr: &Value| {
        let head = pr["head"]["sha"].as_str().unwrap();
        let base = pr["base"]["sha"].as_str().unwrap();
        let tree = git(&["rev-parse", &format!("{head}^{{tree}}")]);
        let merged = git(&["commit-tree", &tree, "-p", base, "-p", head, "-m", "merge"]);
        save(
            "jobs",
            json!({"total_count":2,"jobs":[{"name":"verify","run_id":9,"run_attempt":1,"head_sha":head,"status":"completed","conclusion":"success",
            "steps":[{"name":format!("Record tree for PR #{} base {base} merge {merged}",pr["number"]),"status":"completed","conclusion":"success"},
            {"name":format!("Verified tree {tree}"),"status":"completed","conclusion":"success"}]},
            {"name":"docs","run_id":9,"run_attempt":1,"head_sha":head,"status":"completed","conclusion":"success"}]}),
        );
        let verified = || {
            save(
                "ci",
                json!({"workflow_runs":[{"id":9,"run_attempt":1,"event":"pull_request","name":"Verify","head_sha":head,
            "head_branch":pr["head"]["ref"],"status":"completed","conclusion":"success","pull_requests":[pr]}]}),
            )
        };
        verified();
    };
    helpers::green(save, &base);
    let first = published(0, &base, &reports[0], 7);
    let head = first["head"]["sha"].as_str().unwrap();
    w.stop();
    expose(&first, "first", false);
    w.start();
    wait(&root, "first CI", || helpers::pending(&root, head) > 0);
    let queued = if mode == "fresh" {
        String::new()
    } else {
        let commit = deliver(&mut w, &repo, "third", "main", &["third"]);
        arrival_passed(&w, "third", &base);
        commit
    };
    assert_eq!(posts().len(), 1);
    if mode == "moved" {
        wait(&root, "confirmed publication", || {
            exists(
                "SELECT 1 FROM landing_publication_bindings WHERE report='ws-first-report' AND confirmed=1",
            )
        });
        let review = helpers::review(&w, "ws-first-task", head, None);
        helpers::judge(
            &w,
            "ws-first-task",
            "ws-first-report",
            "superseded",
            &review,
        );
        w.stop();
        git(&["switch", "-qc", "upstream", "main"]);
        fs::write(repo.join("upstream"), "upstream").unwrap();
        git(&["add", "upstream"]);
        git(&["commit", "-qm", "upstream"]);
        let moved = git(&["rev-parse", "HEAD"]);
        git(&["push", "-q", "origin", "HEAD:main"]);
        git(&["switch", "-q", "main"]);
        helpers::green(save, &moved);
        let mut foreign = first.clone();
        foreign["number"] = json!(99);
        foreign["head"]["ref"] = json!("another");
        helpers::running(save, head, &foreign, "in_progress");
        w.start();
        let waiting = format!("waits for the Verify run of {head}");
        wait(&root, "another PR's run keeps the lane", || {
            fs::read_to_string(root.join("server.stderr")).is_ok_and(|log| log.contains(&waiting))
        });
        arrival_passed(&w, "third", &moved);
        assert_eq!(posts().len(), 1);
        assert!(!root.join("cancelled").exists());
        w.stop();
        verify(&first);
        w.start();
        let next = published(1, &moved, &queued, 8);
        assert!(!sent.exists() && !hold.exists());
        let other = next["head"]["sha"].as_str().unwrap();
        w.stop();
        expose(&next, "third", false);
        w.start();
        wait(&root, "independent CI on moved main", || {
            helpers::pending(&root, other) > 0
        });
        verify(&next);
        let review = helpers::review(&w, "ws-third-task", other, None);
        w.apply("repair-moved","worker-b",json!({"operation":"comment","landing_review":true,"thread":"ws-third-task","report":"ws-third-report",
            "body":json!({"review":review,"verdict":"blocker"}).to_string()}));
        wait(&root, "repair on moved main", || {
            exists(
                "SELECT 1 FROM landing_progress WHERE report='ws-third-report' AND status='retry'",
            ) && exists(
                "SELECT 1 FROM workspace_comments WHERE thread='ws-third-task' AND id GLOB 'repair-*'",
            )
        });
        assert!(!root.join("cancelled").exists());
        let again = published(2, &moved, &reports[0], 7);
        let rebuilt = again["head"]["sha"].as_str().unwrap();
        assert!(exists(&format!(
            "SELECT 1 FROM landing_publication_bindings WHERE report='ws-first-report' AND base='{moved}' AND head='{rebuilt}'"
        )));
        assert!(!sent.exists() && !hold.exists());
        let pushes = fs::read_to_string(root.join("builtin-bin/pushes")).unwrap();
        assert_eq!(pushes.lines().count(), 3);
        return;
    }
    if mode == "off-lane" {
        reviewed_off_lane(&mut w);
        assert!(exists(
            "SELECT 1 FROM landing_checks WHERE report='ws-first-report' AND json_extract(snapshot,'$.publishing')=1"
        ));
        assert!(!sent.exists() && !hold.exists());
        return;
    }
    if mode == "cancel" {
        w.apply(
            "cancel-first",
            "commander",
            json!({"operation":"cancel","task":"ws-first-task",
            "expected":w.basis_for("ws-first-task"),"reason":"Withdraw while Verify is running"}),
        );
        w.stop();
        w.start();
        published(1, &base, &queued, 8);
        assert!(root.join("cancelled").exists());
        assert!(!sent.exists() && !hold.exists());
        return;
    }
    verify(&first);
    let prior = helpers::review(&w, "ws-first-task", head, None);
    let parked = || {
        exists(
            "SELECT 1 FROM landing_checks WHERE report='ws-first-report' AND json_extract(snapshot,'$.review_wait')=1 AND json_extract(snapshot,'$.publishing') IS NULL",
        )
    };
    if mode == "fresh" {
        wait(&root, "parked review", parked);
        w.stop();
        expose(&first, "first", true);
        verify(&first);
        w.start();
        let fresh = updated(&root, &prior);
        helpers::judge(&w, "ws-first-task", "ws-first-report", "fresh", &fresh);
        wait(&root, "merge after the newer decision", || sent.exists());
        assert_eq!(
            serde_json::from_slice::<Value>(&fs::read(sent).unwrap()).unwrap()["sha"],
            head
        );
        return;
    }
    let third = published(1, &base, &queued, 8);
    assert!(parked());
    assert!(!sent.exists() && !hold.exists());
    w.stop();
    expose(&third, "third", false);
    w.start();
    let other = third["head"]["sha"].as_str().unwrap();
    wait(&root, "second CI after restart", || {
        helpers::pending(&root, other) > 0
    });
    verify(&third);
    let review = helpers::review(&w, "ws-third-task", other, None);
    w.apply("repair-third","worker-b",json!({"operation":"comment","landing_review":true,"thread":"ws-third-task","report":"ws-third-report",
        "body":json!({"review":review,"verdict":"blocker"}).to_string()}));
    wait(&root, "second repair", || {
        exists("SELECT 1 FROM landing_progress WHERE report='ws-third-report' AND status='retry'")
            && exists(
                "SELECT 1 FROM workspace_comments WHERE thread='ws-third-task' AND id GLOB 'repair-*'",
            )
    });
    w.stop();
    expose(&first, "first", true);
    verify(&first);
    fs::remove_file(root.join(first["head"]["ref"].as_str().unwrap())).unwrap();
    fs::write(root.join("missing-pr"), "").unwrap();
    w.start();
    helpers::judge(&w, "ws-first-task", "ws-first-report", "old", &prior);
    fs::write(root.join("fail-read"), "pulls?").unwrap();
    wait(&root, "fresh lookup", || root.join("read-failed").exists());
    fs::remove_file(root.join("read-failed")).unwrap();
    wait(&root, "missing lookup result", || {
        fs::read_to_string(root.join("missing-pr"))
            .unwrap()
            .lines()
            .any(|b| first["head"]["ref"] == b)
    });
    assert!(!sent.exists() && !hold.exists());
    assert_eq!(posts().len(), 2);
    save(first["head"]["ref"].as_str().unwrap(), first.clone());
    let fresh = helpers::review(&w, "ws-first-task", head, Some(&prior));
    wait(&root, "parked after the old pass", parked);
    w.stop();
    fs::write(root.join("count-polls"), "").unwrap();
    w.start();
    scans(&root, &db);
    assert!(!root.join("polls").exists());
    assert!(!sent.exists() && !hold.exists());
    helpers::judge(&w, "ws-first-task", "ws-first-report", "fresh", &fresh);
    wait(&root, "authorized merge", || sent.exists());
    assert!(hold.exists());
    assert!(exists(
        "SELECT 1 FROM landing_install_fence WHERE report='ws-first-report'"
    ));
    assert_eq!(posts().len(), 2);
    assert_eq!(
        fs::read_to_string(root.join("builtin-bin/pushes"))
            .unwrap()
            .lines()
            .count(),
        2
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(sent).unwrap()).unwrap()["sha"],
        head
    );
    reviewed_off_lane(&mut w);
    assert!(exists(
        "SELECT 1 FROM landing_install_fence WHERE report='ws-first-report'"
    ));
}
