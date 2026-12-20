use super::*;

pub fn cases() -> Result {
    workflow_cases()?;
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
    let base = commit(
        "src/code.rs",
        "docs/design/reviews/input.md .github/ISSUE_TEMPLATE/Design.md",
    )?;
    let code = commit("src/new.rs", "code")?;
    let docs = commit("docs/design/reviews/Plain Notes.md", "text")?;
    let input = commit("docs/design/reviews/input.md", "contract")?;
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
        "docs/adr/New Decision.md",
        "A record used by the ADR corpus",
    )?;
    let adr_merge = merge(&advanced, &adr)?;
    git(&["checkout", "--detach", &code])?;
    let lookalike = commit("docs/design/reviews-extra/Notes.md", "unknown folder")?;
    let lookalike_merge = merge(&advanced, &lookalike)?;
    git(&["checkout", "--detach", &docs])?;
    let data = commit("docs/design/reviews/index.json", "{}")?;
    let data_merge = merge(&advanced, &data)?;
    git(&["checkout", "--detach", &code])?;
    let agent = commit(".agents/example.yaml", "version: 1")?;
    let agent_merge = merge(&advanced, &agent)?;
    git(&["checkout", "--detach", &code])?;
    let workflow = commit(".github/workflows/verify.yml", "workflow")?;
    let workflow_merge = merge(&advanced, &workflow)?;
    git(&["checkout", "--detach", &code])?;
    let template = commit(".github/ISSUE_TEMPLATE/Design.md", "template")?;
    let template_merge = merge(&advanced, &template)?;
    git(&["checkout", "--detach", &code])?;
    let mixed = commit("src/consumer.rs", "changed code")?;
    let mixed_merge = merge(&advanced, &mixed)?;
    git(&["checkout", "--detach", &docs])?;
    let reader = commit(
        "src/read.rs",
        r#"fn main() { assert_eq!(include_str!("../docs/design/reviews/Plain Notes.md"), "text"); }"#,
    )?;
    let before = merge(&docs, &reader)?;
    git(&["checkout", "--detach", &docs])?;
    let prose = commit("docs/design/reviews/Plain Notes.md", "changed")?;
    let after = merge(&prose, &reader)?;
    reuse_cases(dir, &docs, &reader, &before, &prose, &after)?;
    let pull = |draft, a: &str, b: &str, checkout: &str| {
        classify(dir, "pull_request", draft, (a, b, checkout), false, || None)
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
    assert_eq!(
        pull(false, &advanced, &agent, &agent_merge)?["profile"],
        "full"
    );
    assert_eq!(
        pull(false, &advanced, &workflow, &workflow_merge)?["profile"],
        "full"
    );
    assert_eq!(
        pull(false, &advanced, &template, &template_merge)?["profile"],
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
            (&advanced, &docs, &docs_merge),
            false,
            || unreachable!()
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
            (&advanced, &docs, &docs_merge),
            false,
            || unreachable!()
        )?["profile"],
        "full"
    );
    let push = |a: &str, b: &str, verified| {
        classify(dir, "push", false, (a, b, b), verified, || unreachable!())
    };
    assert_eq!(
        push(&base, &code, true)?,
        json!({"profile":"full","run":false,"skip":true,"seed":false,"playwright":"all"})
    );
    assert_eq!(push(&base, &spec, true)?["seed"], true);
    assert_eq!(push(&spec, &toolchain, true)?["seed"], true);
    assert_eq!(push(&toolchain, &other, true)?["seed"], false);
    assert_eq!(push(&base, &spec, false)?["seed"], false);
    assert_eq!(
        push(&code, &docs, false)?,
        json!({"profile":"full","run":true,"skip":false,"seed":false,"playwright":"all"})
    );
    assert_eq!(push("unknown", &other, true)?["seed"], true);
    let scope = |files: &[&str]| {
        let files: Vec<String> = files.iter().map(|f| f.to_string()).collect();
        playwright_scope(dir, &files)
    };
    for path in ["web/tests/a.spec.ts", "web/tests/b.spec.ts"] {
        commit(path, "spec")?;
    }
    assert_eq!(scope(&["docs/design/reviews/Plain Notes.md"]), "none");
    assert_eq!(
        scope(&["crates/ac-cli/src/docs/spec/Rules.lean", "lean-toolchain"]),
        "none"
    );
    assert_eq!(
        scope(&["web/tests/b.spec.ts", "web/tests/a.spec.ts"]),
        "tests/a.spec.ts tests/b.spec.ts"
    );
    assert_eq!(
        scope(&["web/tests/a.spec.ts", "docs/design/reviews/Plain Notes.md"]),
        "tests/a.spec.ts"
    );
    for boundary in [
        "web/src/Composer.svelte",
        "web/src/tokens.css",
        "web/static/x.png",
        "web/tests/workspace-fixture.ts",
        "web/tests/comment-fixture.ts",
        "web/playwright.config.ts",
        "web/package.json",
        "web/package-lock.json",
        "web/Workspace.md",
        "crates/ac-cli/src/workspace/board/view.rs",
        "crates/ac-cli/src/docs/mod.rs",
        "Cargo.lock",
        "tools/xtask/ci.rs",
        ".github/workflows/verify.yml",
        "web/tests/gone.spec.ts",
        "web/tests/sub/deep.spec.ts",
        "docs/input.md",
        "docs/adr/.review-note.md",
        "unknown/file",
    ] {
        assert_eq!(
            scope(&["docs/design/reviews/Plain Notes.md", boundary]),
            "all",
            "{boundary}"
        );
    }
    assert_eq!(scope(&[]), "all");
    commit("web/tests/two words.spec.ts", "spec")?;
    assert_eq!(scope(&["web/tests/two words.spec.ts"]), "all");
    assert_eq!(
        pull(false, &advanced, &docs, &docs_merge)?["playwright"],
        "none"
    );
    assert_eq!(
        pull(false, &advanced, &mixed, &mixed_merge)?["playwright"],
        "all"
    );
    spec_import_cases();
    for entry in std::fs::read_dir("web/tests")? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "ts") {
            let text = std::fs::read_to_string(&path)?;
            assert!(
                !imports_spec(&text),
                "spec dependency in {}",
                path.display()
            );
        }
    }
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

fn workflow_cases() -> Result {
    let workflow = fs::read_to_string(".github/workflows/verify.yml")?;
    let types = workflow
        .lines()
        .skip_while(|l| *l != "  pull_request:")
        .nth(1)
        .and_then(|l| l.trim().strip_prefix("types: ["))
        .and_then(|l| l.strip_suffix(']'))
        .ok_or("pull_request lacks types")?;
    for kind in ["opened", "synchronize", "reopened", "ready_for_review"] {
        assert!(
            types.split(',').any(|t| t.trim() == kind),
            "pull_request types lack {kind}"
        );
    }
    assert!(workflow.contains("CI_PR_NUMBER: ${{ github.event.pull_request.number }}"));
    Ok(())
}

fn reuse_cases(
    dir: &Path,
    base: &str,
    head: &str,
    before: &str,
    moved: &str,
    after: &str,
) -> Result {
    let tree = |rev: &str| {
        output(
            command("git")
                .current_dir(dir)
                .args(["rev-parse", &format!("{rev}^{{tree}}")]),
        )
    };
    let old = tree(before)?;
    let new = tree(after)?;
    let step = |name: String| json!({"name":name,"status":"completed","conclusion":"success"});
    let job = |name: &str| json!({"name":name,"run_id":5,"run_attempt":1,"head_sha":head,"status":"completed","conclusion":"success"});
    let mut verify = job("verify");
    verify["steps"] = json!([
        step(format!("Verified tree {old}")),
        step(format!("Record tree for PR #7 base {base} merge {before}"))
    ]);
    let mut jobs = vec![verify];
    jobs.extend(["formal", "rust", "web", "docs"].map(job));
    let check = |base: &str, tree: &str, jobs: &[Value]| {
        matching_run(head, base, tree, 7, Some(9), |path| {
            if path.starts_with("actions/workflows/verify.yml/runs?") {
                let run = |id, status: &str| json!({"name":"Verify","event":"pull_request","head_sha":head,"id":id,"run_attempt":1,"status":status,"conclusion":"success","pull_requests":[{"number":7}]});
                Ok(
                    json!({"total_count":2,"workflow_runs":[run(9,"in_progress"),run(5,"completed")]}),
                )
            } else {
                assert_eq!(path, "actions/runs/5/jobs?per_page=100");
                Ok(json!({"total_count":jobs.len(),"jobs":jobs}))
            }
        })
    };
    let plan = |base, merge, tree, draft| {
        classify(
            dir,
            "pull_request",
            draft,
            (base, head, merge),
            false,
            || check(base, tree, &jobs).unwrap(),
        )
    };
    assert_eq!(plan(base, before, &old, false)?["profile"], "docs-only");
    assert_eq!(plan(base, before, &old, false)?["reused"], 5);
    assert_eq!(plan(base, before, &old, true)?["run"], false);
    assert_eq!(check(base, &new, &jobs)?, None);
    assert_eq!(check(moved, &old, &jobs)?, None);
    assert_eq!(plan(moved, after, &new, false)?["profile"], "full");
    assert_eq!(check(moved, &new, &jobs)?, None);
    for i in 1..jobs.len() {
        jobs[i]["conclusion"] = json!("skipped");
        assert!(check(base, &old, &jobs).is_err());
        jobs[i]["conclusion"] = json!("success");
    }
    Ok(())
}

fn imports_spec(text: &str) -> bool {
    let quote = |c: char| matches!(c, '\'' | '"' | '`');
    text.match_indices(".spec").any(|(at, found)| {
        let before = text[..at].rsplit(quote).next().unwrap_or("");
        let after = text[at + found.len()..].split(quote).next().unwrap_or("");
        let end = after
            .chars()
            .next()
            .is_none_or(|c| matches!(c, '.' | '?' | '#'));
        let plain = |part: &str| !part.contains(char::is_whitespace) && !part.contains(['\n', ';']);
        end && plain(before)
            && plain(after)
            && text[at + found.len()..].len() > after.len()
            && !before.is_empty()
    })
}

fn spec_import_cases() {
    assert!(imports_spec("import { a } from './b.spec.ts';"));
    assert!(imports_spec("it's\nimport(\"../tests/b.spec\")"));
    assert!(!imports_spec(
        "import { a } from './special-fixture.ts'; // a.spec.ts note"
    ));
    assert!(!imports_spec("import { a } from './a.special.ts';"));
    assert!(!imports_spec("import { a } from '@playwright/test';"));
    assert!(imports_spec("import { a } from './b.spec.mts';"));
    assert!(imports_spec("import { a } from '@/tests/b.spec';"));
    assert!(imports_spec("import { a } from './b.spec.ts?x';"));
}
