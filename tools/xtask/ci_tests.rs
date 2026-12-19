use super::*;

pub fn cases() -> Result {
    reuse_cases()?;
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let assets = dir.join("assets");
    fs::create_dir(&assets)?;
    assert!(crate::overlord::check_bundle(&assets).is_err());
    fs::write(assets.join("index-fixture.js"), "export default 1")?;
    crate::overlord::check_bundle(&assets)?;
    assert!(dashboard_fits(102400) && !dashboard_fits(102401));
    let git = |args: &[&str]| output(command("git").current_dir(dir).args(args));
    git(&["init", "-q"])?;
    let commit = |path: &str, content: &str| -> Result<String> {
        let file = dir.join(path);
        fs::create_dir_all(file.parent().unwrap())?;
        fs::write(file, content)?;
        git(&["add", "."])?;
        git(&[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=ci@localhost",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "change",
        ])?;
        git(&["rev-parse", "HEAD"])
    };
    let base = commit("src/code.rs", "code")?;
    let code = commit("src/new.rs", "code")?;
    let docs = commit("docs/design/reviews/Plain Notes.md", "text")?;
    let input = commit("docs/input.md", "contract")?;
    let spec = commit("crates/ac-cli/src/docs/spec/Rules.lean", "rules")?;
    let toolchain = commit("lean-toolchain", "toolchain")?;
    let other = commit("crates/ac-cli/src/docs/spec/readme.txt", "other")?;
    let tree = git(&["rev-parse", "HEAD^{tree}"])?;
    let merge = |base: &str, branch: &str| -> Result<String> {
        git(&["checkout", "--detach", base])?;
        git(&[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=ci@localhost",
            "-c",
            "commit.gpgsign=false",
            "merge",
            "--no-ff",
            "--no-edit",
            branch,
        ])?;
        git(&["rev-parse", "HEAD"])
    };
    git(&["checkout", "--detach", &code])?;
    let advanced = commit("src/advanced.rs", "other code")?;
    let docs_merge = merge(&advanced, &docs)?;
    let code_merge = merge(&base, &code)?;
    let input_merge = merge(&advanced, &input)?;
    let spec_merge = merge(&advanced, &spec)?;
    git(&["checkout", "--detach", &code])?;
    let adr = commit(
        "docs/adr/.review-note.md",
        "A record used by the ADR corpus",
    )?;
    let adr_merge = merge(&advanced, &adr)?;
    git(&["checkout", "--detach", &code])?;
    let lookalike = commit("docs/design/reviews-extra/Notes.md", "unknown folder")?;
    let lookalike_merge = merge(&advanced, &lookalike)?;
    git(&["checkout", "--detach", &docs])?;
    let data = commit("docs/design/reviews/index.json", "{}")?;
    let data_merge = merge(&advanced, &data)?;
    git(&["checkout", "--detach", &docs])?;
    let mixed = commit("src/consumer.rs", "changed code")?;
    let mixed_merge = merge(&advanced, &mixed)?;
    let pull = |draft, a: &str, b: &str, checkout: &str| {
        classify(dir, "pull_request", draft, a, b, checkout, false)
    };
    assert_eq!(pull(true, &base, &code, &code_merge)?["run"], false);
    assert_eq!(pull(false, &base, &code, &code_merge)?["profile"], "full");
    assert_eq!(
        pull(false, &advanced, &docs, &docs_merge)?["profile"],
        "docs-only"
    );
    assert_eq!(
        pull(false, &advanced, &input, &input_merge)?["profile"],
        "full"
    );
    assert_eq!(
        pull(false, &advanced, &mixed, &mixed_merge)?["profile"],
        "full"
    );
    assert_eq!(pull(false, &advanced, &adr, &adr_merge)?["profile"], "full");
    assert_eq!(
        pull(false, &advanced, &lookalike, &lookalike_merge)?["profile"],
        "full"
    );
    assert_eq!(
        pull(false, &advanced, &data, &data_merge)?["profile"],
        "full"
    );
    assert_ne!(git(&["merge-base", &advanced, &docs])?, advanced);
    for (a, b, checkout) in [
        (&input, &docs, &docs_merge),
        (&code, &docs, &docs_merge),
        (&advanced, &docs, &docs),
        (&advanced, &input, &docs_merge),
    ] {
        assert!(pull(false, a, b, checkout).is_err());
    }
    assert!(pull(false, "bad", &docs, &docs_merge).is_err());
    assert_eq!(pull(false, &advanced, &spec, &spec_merge)?["seed"], false);
    git(&["update-ref", "refs/heads/synthetic", &docs_merge])?;
    let shallow = tempfile::tempdir()?;
    let source = format!("file://{}", dir.display());
    output(
        command("git")
            .args([
                "clone",
                "--quiet",
                "--depth",
                "2",
                "--branch",
                "synthetic",
                &source,
            ])
            .arg(shallow.path()),
    )?;
    assert_eq!(
        classify(
            shallow.path(),
            "pull_request",
            false,
            &advanced,
            &docs,
            &docs_merge,
            false
        )?["profile"],
        "docs-only"
    );
    let receipt = tempfile::tempdir()?;
    output(
        command("git")
            .args([
                "clone",
                "--quiet",
                "--depth",
                "1",
                "--branch",
                "synthetic",
                &source,
            ])
            .arg(receipt.path()),
    )?;
    require_pull_snapshot(receipt.path(), &advanced, &docs, &docs_merge)?;
    assert!(require_pull_snapshot(receipt.path(), &code, &docs, &docs_merge).is_err());
    assert_eq!(
        classify(
            receipt.path(),
            "pull_request",
            false,
            &advanced,
            &docs,
            &docs_merge,
            false
        )?["profile"],
        "full"
    );
    let push = |a: &str, b: &str, verified| classify(dir, "push", false, a, b, b, verified);
    assert_eq!(
        push(&base, &code, true)?,
        json!({"profile":"full","run":false,"skip":true,"seed":false})
    );
    assert_eq!(push(&base, &spec, true)?["seed"], true);
    assert_eq!(push(&spec, &toolchain, true)?["seed"], true);
    assert_eq!(push(&toolchain, &other, true)?["seed"], false);
    assert_eq!(push(&base, &spec, false)?["seed"], false);
    assert_eq!(
        push(&code, &docs, false)?,
        json!({"profile":"full","run":true,"skip":false,"seed":false})
    );
    assert_eq!(push("unknown", &other, true)?["seed"], true);
    let step = |name: &str| json!({"name":name,"status":"completed","conclusion":"success"});
    let marked = step("Scope self-test (seed Lean)");
    let mut response = json!({"total_count":1,"jobs":[{"name":"plan","run_id":8,
        "run_attempt":1,"head_sha":spec,"status":"completed","conclusion":"success","steps":[marked]}]});
    assert!(requested(&response, 8, &spec)?);
    assert!(requested(&response, 9, &spec).is_err());
    assert!(requested(&response, 8, &code).is_err());
    response["total_count"] = json!(2);
    assert!(requested(&response, 8, &spec).is_err());
    response["total_count"] = json!(1);
    response["jobs"][0]["status"] = json!("in_progress");
    assert!(requested(&response, 8, &spec).is_err());
    response["jobs"][0]["status"] = json!("completed");
    let failed =
        json!({"name":"Scope self-test (seed Lean)","status":"completed","conclusion":"failure"});
    for steps in [
        json!([]),
        json!([step("Scope self-test")]),
        json!([failed]),
        json!([{"name":"Scope self-test (seed Lean)","status":"in_progress","conclusion":"success"}]),
        json!([marked, marked]),
        json!([marked, failed]),
    ] {
        response["jobs"][0]["steps"] = steps;
        assert!(!requested(&response, 8, &spec)?);
    }
    response["jobs"][0]["run_attempt"] = json!(2);
    assert!(requested(&response, 8, &spec).is_err());
    let verify = |id: u64, number: u64, result: &str| {
        json!({"name":"Verify","event":"pull_request","head_sha":code,"id":id,"run_attempt":1,"status":"completed",
            "conclusion":result,"pull_requests":[{"number":number}]})
    };
    let green = verify(1, 7, "success");
    let failed = verify(2, 7, "failure");
    let foreign = verify(3, 8, "success");
    let read = |page: Value, attempt: u64, seen: &str, stamp: &str| {
        proof(&other, &base, &tree, |path| {
            if path.starts_with("pulls?") {
                Ok(
                    json!([{"number":7,"merge_commit_sha":other,"merged_at":"now","base":{"ref":"main"},"head":{"sha":code}}]),
                )
            } else if path.starts_with("actions/workflows/verify.yml/runs?") {
                Ok(page.clone())
            } else if path == "actions/runs/1/jobs?per_page=100"
                || path == "actions/runs/3/jobs?per_page=100"
            {
                let (id, recorded) = if path.starts_with("actions/runs/3/") {
                    (
                        3,
                        format!("Record tree for PR #8 base {base} merge {other}"),
                    )
                } else {
                    (1, stamp.to_owned())
                };
                Ok(
                    json!({"total_count":1,"jobs":[{"name":"verify","conclusion":"success",
                        "run_id":id,"status":"completed",
                        "run_attempt":attempt,"head_sha":code,"steps":[
                        step(&format!("Verified tree {seen}")),step(&recorded)
                    ]}]}),
                )
            } else {
                Err("Unexpected GitHub call".into())
            }
        })
    };
    let page =
        |runs: Value| json!({"total_count":runs.as_array().unwrap().len(),"workflow_runs":runs});
    let probe = |runs, seen: &str, stamp: &str| read(page(runs), 1, seen, stamp);
    let stamp = format!("Record tree for PR #7 base {base} merge {other}");
    assert!(probe(json!([green]), &tree, &stamp)?);
    let partial = json!({"total_count":2,"workflow_runs":[green]});
    assert!(read(partial, 1, &tree, &stamp).is_err());
    for key in ["id", "name", "head_sha", "event"] {
        let mut incomplete = failed.clone();
        incomplete.as_object_mut().unwrap().remove(key);
        assert!(probe(json!([incomplete, green]), &tree, &stamp).is_err());
    }
    for id in [0, 1] {
        assert!(probe(json!([verify(id, 7, "failure"), green]), &tree, &stamp).is_err());
    }
    let mut rerun = green.clone();
    rerun["run_attempt"] = json!(2);
    assert!(probe(json!([rerun]), &tree, &stamp).is_err());
    assert!(read(page(json!([rerun])), 2, &tree, &stamp)?);
    assert!(!probe(json!([green]), &base, &stamp)?);
    assert!(!probe(json!([green]), "", &stamp)?);
    assert!(!probe(json!([green, failed]), &tree, &stamp)?);
    assert!(!probe(json!([foreign, failed, green]), &tree, &stamp)?);
    let mut pending = failed.clone();
    pending["status"] = json!("in_progress");
    pending["conclusion"] = Value::Null;
    assert!(!probe(json!([green, pending, foreign]), &tree, &stamp)?);
    pending["pull_requests"] = json!([]);
    assert!(!probe(json!([green, pending]), &tree, &stamp)?);
    pending["pull_requests"] = json!([{}]);
    assert!(!probe(json!([green, pending]), &tree, &stamp)?);
    assert!(probe(json!([foreign, green]), &tree, &stamp)?);
    assert!(!probe(json!([green]), &tree, "")?);
    assert!(!probe(json!([green]), &tree, &stamp.replace("#7", "#8"))?);
    assert!(!probe(json!([green]), &tree, &stamp.replace(&base, &code))?);
    assert!(!probe(
        json!([green]),
        &tree,
        &stamp.replace(&other, &"A".repeat(40))
    )?);
    let mut detached = green.clone();
    detached["pull_requests"] = json!([]);
    assert!(probe(json!([detached]), &tree, &stamp)?);
    assert!(!probe(
        json!([detached]),
        &tree,
        &stamp.replace("#7", "#8")
    )?);
    assert!(probe(json!([]), &tree, &stamp).is_err());
    let mut jobs =
        json!({"plan":{"result":"success","outputs":{"profile":"full","execute":"true"}}});
    for name in ["formal", "rust", "web", "docs"] {
        jobs[name] = json!({"result":"success"});
    }
    require(&jobs)?;
    jobs["rust"]["result"] = json!("skipped");
    assert!(require(&jobs).is_err());
    jobs["plan"]["outputs"]["profile"] = json!("docs-only");
    require(&jobs)?;
    jobs["docs"]["result"] = json!("failure");
    assert!(require(&jobs).is_err());
    let caches = [
        "lean-c", "lean-b", "lean-a", "verify-b", "verify-a", "other", "pr", "pr", "pr",
    ]
    .iter()
    .enumerate()
    .map(|(i, key)| {
        let reference = if i < 6 {
            "refs/heads/main".into()
        } else {
            format!("refs/pull/{i}/merge")
        };
        json!({"key":key,"id":i,"ref":reference,"size_in_bytes":5,"created_at":format!("{}",9-i)})
    })
    .collect();
    assert_eq!(
        deletions(caches, |pr| pr == 7)?
            .iter()
            .map(|row| row.0)
            .collect::<Vec<_>>(),
        [2, 4, 7]
    );
    Ok(())
}

fn reuse_cases() -> Result {
    let workflow = fs::read_to_string(".github/workflows/verify.yml")?;
    let types = workflow
        .lines()
        .skip_while(|l| *l != "  pull_request:")
        .skip(1)
        .find(|l| l.trim_start().starts_with("types:"))
        .ok_or("pull_request lacks types")?;
    for kind in ["opened", "synchronize", "reopened", "ready_for_review"] {
        assert!(types.contains(kind), "pull_request types lack {kind}");
    }
    assert!(workflow.contains("CI_PR_NUMBER: ${{ github.event.pull_request.number }}"));
    let mut held = json!({"profile":"full","run":false,"skip":false,"seed":false});
    assert!(!apply_reuse(&mut held) && held["profile"] == "full");
    let mut skipped = json!({"profile":"full","run":false,"skip":true,"seed":true});
    assert!(!apply_reuse(&mut skipped) && skipped["profile"] == "full");
    let mut running = json!({"profile":"full","run":true,"skip":false,"seed":false});
    assert!(apply_reuse(&mut running));
    assert_eq!(
        running,
        json!({"profile":"docs-only","run":true,"skip":false,"seed":false})
    );
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let git = |args: &[&str]| output(command("git").current_dir(dir).args(args));
    git(&["init", "-q"])?;
    let save = |files: &[(&str, &str)], gone: &[&str]| -> Result<String> {
        for (path, text) in files {
            let file = dir.join(path);
            fs::create_dir_all(file.parent().unwrap())?;
            fs::write(file, text)?;
        }
        for path in gone {
            fs::remove_file(dir.join(path))?;
        }
        git(&["add", "-A"])?;
        git(&[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=ci@localhost",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "change",
        ])?;
        git(&["rev-parse", "HEAD"])
    };
    let start = save(
        &[
            ("src/a.rs", "code"),
            ("docs/design/reviews/A.md", "a"),
            ("docs/design/reviews/B.md", "b"),
            ("docs/design/reviews/Own.md", "1\n2\n3\n4\n5\n6\n7\n8\n9\n"),
            ("docs/input.md", "input"),
            ("docs/design/reviews/data.json", "{}"),
        ],
        &[],
    )?;
    let from_start = |name: &str| git(&["checkout", "-q", "-B", name, &start]);
    from_start("pr")?;
    let head = save(
        &[
            ("src/p.rs", "code"),
            ("docs/design/reviews/Own.md", "pr\n2\n3\n4\n5\n6\n7\n8\n9\n"),
        ],
        &[],
    )?;
    let moved = |name: &str, files: &[(&str, &str)], gone: &[&str]| -> Result<(String, String)> {
        from_start(name)?;
        let base = save(files, gone)?;
        git(&[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=ci@localhost",
            "-c",
            "commit.gpgsign=false",
            "merge",
            "-q",
            "--no-ff",
            "--no-edit",
            &head,
        ])?;
        Ok((base, git(&["rev-parse", "HEAD"])?))
    };
    let prose = moved("prose", &[("docs/design/reviews/A.md", "a2")], &[])?;
    let code = moved("code", &[("src/other.rs", "x")], &[])?;
    let input = moved("input", &[("docs/input.md", "i2")], &[])?;
    let data = moved("data", &[("docs/design/reviews/data.json", "[]")], &[])?;
    let overlap = moved(
        "overlap",
        &[(
            "docs/design/reviews/Own.md",
            "1\n2\n3\n4\n5\n6\n7\n8\nmain\n",
        )],
        &[],
    )?;
    let deleted = moved("deleted", &[], &["docs/design/reviews/B.md"])?;
    let reusable =
        |old: &str, (new, merge): &(String, String)| base_move_reusable(dir, old, new, merge);
    assert!(reusable(&start, &prose));
    for case in [&code, &input, &data, &overlap, &deleted] {
        assert!(!reusable(&start, case));
    }
    assert!(base_move_reusable(dir, &start, &start, &head));
    assert!(!reusable(&prose.0, &code), "old base must be an ancestor");
    assert!(!reusable("bad", &prose));
    let step = |name: &str| json!({"name":name,"status":"completed","conclusion":"success"});
    let run = |id: u64, status: &str, conclusion: Value| {
        json!({"name":"Verify","event":"pull_request","head_sha":head,"id":id,"run_attempt":1,
            "status":status,"conclusion":conclusion,"pull_requests":[{"number":7}]})
    };
    let stamp = format!("Record tree for PR #7 base {start} merge {head}");
    let tree = format!("Verified tree {head}");
    let plan = |runs: Vec<Value>, steps: Vec<Value>, case: &(String, String), current: u64| {
        reuse(
            dir,
            (&head, &case.0, &case.1),
            (7, current),
            &|path: &str| {
                if path.starts_with("actions/workflows/verify.yml/runs?") {
                    Ok(json!({"total_count":runs.len(),"workflow_runs":runs}))
                } else {
                    Ok(
                        json!({"total_count":1,"jobs":[{"name":"verify","run_id":5,"run_attempt":1,
                    "head_sha":head,"status":"completed","conclusion":"success","steps":steps}]}),
                    )
                }
            },
        )
    };
    let good = vec![step(&tree), step(&stamp)];
    let green = run(5, "completed", json!("success"));
    let now = run(9, "in_progress", Value::Null);
    let said = plan(vec![green.clone(), now.clone()], good.clone(), &prose, 9);
    assert!(said.is_some_and(|m| m.contains("passing run 5")));
    assert!(plan(vec![green.clone(), now], good.clone(), &prose, 0).is_none());
    assert!(plan(vec![green.clone()], good.clone(), &code, 9).is_none());
    assert!(plan(vec![green.clone()], good.clone(), &overlap, 9).is_none());
    let draft = vec![step("Verified tree none")];
    assert!(plan(vec![green.clone()], draft, &prose, 9).is_none());
    assert!(plan(vec![green.clone()], vec![step(&tree)], &prose, 9).is_none());
    let other = vec![step(&tree), step(&stamp.replace("#7", "#8"))];
    assert!(plan(vec![green.clone()], other, &prose, 9).is_none());
    let newer_failure = run(6, "completed", json!("failure"));
    assert!(plan(vec![green.clone(), newer_failure], good.clone(), &prose, 9).is_none());
    let failed = run(5, "completed", json!("failure"));
    assert!(plan(vec![failed], good.clone(), &prose, 9).is_none());
    assert!(plan(vec![], good, &prose, 9).is_none());
    Ok(())
}
