//! Local GitHub issue and landing doubles. Both single and concurrent PRs use the pushed refs.
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Write},
    os::unix::process::CommandExt,
    path::Path,
    process::{Command, exit},
};

fn body() -> Value {
    serde_json::from_reader(io::stdin()).unwrap()
}

fn issue(dir: &Path, method: &str) {
    writeln!(super::append(&dir.join("calls")), "{method}").unwrap();
    let path = dir.join("remote.json");
    if method != "GET" {
        let mut issue = body();
        issue["number"] = json!(42);
        issue["html_url"] = json!("https://github.com/example/project/issues/42");
        for label in issue["labels"].as_array_mut().unwrap() {
            *label = json!({"name":label});
        }
        fs::write(&path, issue.to_string()).unwrap();
        if std::env::var_os("AC_LOST_REPLY").is_some_and(|v| !v.is_empty()) {
            exit(1);
        }
    }
    println!("{}", fs::read_to_string(path).unwrap());
}

fn issue_watch(dir: &Path, args: &[&str]) {
    let state: Value =
        serde_json::from_slice(&fs::read(dir.join("issue-watch.json")).unwrap()).unwrap();
    let method = flag(args, "--method");
    let path = args
        .iter()
        .find(|arg| arg.starts_with("repos/"))
        .map(|arg| (*arg).to_owned())
        .unwrap_or_default();
    writeln!(
        super::append(&dir.join("issue-watch-calls")),
        "{method} {path}"
    )
    .unwrap();
    if let Some(fail) = state["fail"].as_str().filter(|value| !value.is_empty()) {
        eprintln!("GitHub {fail}");
        exit(1);
    }
    if method != "GET" {
        exit(1);
    }
    let Some((prefix, rest)) = path.split_once("/issues/") else {
        exit(1);
    };
    let repository = prefix.strip_prefix("repos/").unwrap();
    let (number, page) = match rest.split_once('/') {
        Some((number, query)) => {
            let Some(page) = query.strip_prefix("comments?per_page=100&page=") else {
                exit(1);
            };
            let Ok(page) = page.parse::<usize>() else {
                exit(1);
            };
            if page == 0 {
                exit(1);
            }
            (number, Some(page))
        }
        None => (rest, None),
    };
    let issue = &state["issues"][&format!("{repository}#{number}")];
    if issue.is_null() {
        eprintln!("GitHub HTTP 404: Not Found");
        exit(1);
    }
    if let Some(page) = page {
        if let Some(fail) = state["fail_comments"]
            .as_str()
            .filter(|value| !value.is_empty())
        {
            eprintln!("GitHub {fail}");
            exit(1);
        }
        let items = issue["comments"].as_array().unwrap_or_else(|| exit(1));
        let start = (page - 1) * 100;
        let page_items = items.iter().skip(start).take(100).map(|item| {
            // A projection pinned to landing/github.rs is applied as jq would apply it.
            match projection(args) {
                None => item.clone(),
                Some("map({id, body, updated_at, html_url, user: {login: .user.login}})") => {
                    json!({
                        "id": item["id"],
                        "body": item["body"],
                        "updated_at": item["updated_at"],
                        "html_url": item["html_url"],
                        "user": {"login": item["user"]["login"]},
                    })
                }
                Some(other) => panic!("unexpected comment projection {other}"),
            }
        });
        println!("{}", Value::Array(page_items.collect()));
    } else {
        let mut out = serde_json::Map::new();
        out.insert("number".into(), json!(number.parse::<u64>().unwrap()));
        out.insert("state".into(), issue["state"].clone());
        out.insert("closed_at".into(), issue["closed_at"].clone());
        if issue["pull_request"].as_bool() == Some(true) {
            out.insert("pull_request".into(), json!({}));
        }
        match projection(args) {
            // The full reply also carries the body, up to 65536 characters.
            None => {
                out.insert("body".into(), issue["body"].clone());
            }
            Some(
                "{number, state, closed_at} + (if .pull_request then {pull_request} else {} end)",
            ) => (),
            Some(other) => panic!("unexpected issue projection {other}"),
        }
        println!("{}", Value::Object(out));
    }
}

pub fn run(kind: &str, dir: &Path, args: &[&str]) {
    match kind {
        "github-issues" => return issue(dir, flag(args, "--method")),
        "github-issue-watch" => return issue_watch(dir, args),
        "github-git" if args.starts_with(&["remote", "get-url"]) => {
            return println!("https://github.com/owner/repo.git");
        }
        "github-git" => panic!("{}", Command::new(dir.join("real-git")).args(args).exec()),
        _ => (),
    }
    let config: Value =
        serde_json::from_slice(&fs::read(dir.join("scenario.json")).unwrap()).unwrap();
    let scenario = &config["scenario"];
    let mode = scenario["mode"].as_u64().unwrap_or_default();
    if kind == "github-reviewer" {
        let request = body();
        for key in ["requirements", "evidence", "diff"] {
            assert!(request.get(key).is_some());
        }
        let instruction = request["instruction"].as_str().unwrap();
        assert_eq!(
            instruction,
            include_str!("../crates/ac-cli/src/workspace/landing/Landing Review Lens.md")
        );
        // Modes 13 and 14 block only one condition, under a pass or an unreadable verdict.
        let (verdict, condition, basis) = match mode {
            8 => ("blocker", "blocker", "diff shows intent not observed claim"),
            9 => exit(1),
            10 => return println!("not json"),
            13 => (
                "pass",
                "blocker",
                "one condition shows intent not observed claim",
            ),
            14 => (
                "maybe",
                "blocker",
                "one condition shows intent not observed claim",
            ),
            _ => ("pass", "pass", "fake reviewer observed diff and evidence"),
        };
        return println!(
            "{}",
            json!({"verdict":verdict,"detail":format!("fake reviewer {verdict}"),
            "conditions":[{"condition":"fake condition","verdict":condition,"basis":basis}]})
        );
    }
    assert_eq!(kind, "github-gh");
    let root = dir.parent().unwrap();
    writeln!(
        super::append(&root.join("builtin-gh-trace")),
        "{}",
        json!(args)
    )
    .unwrap();
    let file = root.join("builtin-state.json");
    let mut state: Value = if file.exists() {
        serde_json::from_slice(&fs::read(&file).unwrap()).unwrap()
    } else {
        json!({"prs":{},"reruns":0})
    };
    let save = |s: &Value| fs::write(&file, s.to_string()).unwrap();
    let git = |args: &[&str]| {
        let out = Command::new(dir.join("real-git"))
            .arg("--git-dir")
            .arg(root.join("remote.git"))
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    let base = &config["base"];
    let merges = scenario["merges"].as_object().unwrap();
    let single = merges.len() == 1;
    let retry_head = scenario["cancel"].as_str();
    let (conclusion, failed_job) = match mode {
        1 => ("failure", Some("run tests")),
        _ if retry_head.is_some() && state["reruns"] == 0 => ("cancelled", Some("runner")),
        _ => ("success", None),
    };
    let pull = |pr: &Value| {
        let merged = pr["merged"] == true;
        let sha = if merged {
            &merges[pr["head"].as_str().unwrap()]
        } else {
            base
        };
        let repo = json!({"full_name":"owner/repo"});
        json!({"number":pr["number"],"node_id":format!("PR_{}",pr["number"]),
          "state":if merged {"closed"}else{"open"}, "merged":merged,
          "merged_at":merged.then_some("2026-01-01T00:00:00Z"), "merge_commit_sha":merged.then_some(sha),
          "mergeable": mode!=5,"mergeable_state":"clean","user":{"login":"spilist"},
          "head":{"ref":pr["branch"],"sha":pr["head"],"repo":repo},
          "base":{"ref":"main","sha":sha,"repo":repo}})
    };
    let result = match args {
        ["run", "view", "20", ..] if failed_job.is_some() => {
            json!({"jobs":[{"name":failed_job,"conclusion":"failure"}]})
        }
        ["run", "view", ..] => json!({"jobs":[]}),
        ["run", "rerun", ..] => {
            assert!(args.contains(&"--failed"));
            state["reruns"] = json!(state["reruns"].as_u64().unwrap() + 1);
            save(&state);
            json!({})
        }
        ["run", "list", ..] => {
            assert_eq!(flag(args, "--repo"), "owner/repo");
            if args.contains(&"--branch") {
                assert_eq!(flag(args, "--branch"), "main");
                assert_eq!(flag(args, "--event"), "push");
                json!([{"headSha":base,"status":"completed","conclusion":if mode==4{"failure"}else{"success"},"databaseId":999}])
            } else {
                let head = flag(args, "--commit");
                // Mode 2 lets a merge operation ask about the head it was given, as GitHub would answer.
                if single && mode != 2 {
                    assert_eq!(state["prs"]["1"]["head"], head);
                }
                let first = if single {
                    merges.keys().next().unwrap().as_str()
                } else {
                    assert!(merges.contains_key(head));
                    head
                };
                let mut runs = json!([{"headSha":first,"status":"completed","conclusion":"success","databaseId":10,"workflowDatabaseId":1}]);
                if single || retry_head == Some(head) {
                    runs.as_array_mut().unwrap().push(json!({"headSha":head,"status":"completed","conclusion":conclusion,"databaseId":20,"workflowDatabaseId":1}));
                }
                runs
            }
        }
        [
            "api",
            "--hostname",
            "github.com",
            "--method",
            method,
            path,
            ..,
        ] => {
            let path = path.strip_prefix("repos/owner/repo/").unwrap();
            // Mode 2: an observation chose the merge, ending on the review comments it read; the
            // head moves before the merge operation's own lookup, so only that reread sees it.
            if mode == 2 && path.starts_with("pulls?") && state["moved_at"].is_null() {
                let trace = fs::read_to_string(root.join("builtin-gh-trace")).unwrap();
                let calls: Vec<&str> = trace.lines().collect();
                if calls.len() >= 2
                    && calls[calls.len() - 2].contains("/comments")
                    && state["prs"]["1"]["merged"] == false
                {
                    state["prs"]["1"]["head"] = scenario["changed"].clone();
                    state["moved_at"] = json!(calls.len());
                    save(&state);
                }
            }
            let find = |branch: &str| {
                state["prs"]
                    .as_object()
                    .unwrap()
                    .values()
                    .find(|p| p["branch"] == branch)
            };
            match (*method, path) {
                ("GET", p) if p.starts_with("issues/") && p.contains("/comments") => {
                    let number = p.split('/').nth(1).unwrap();
                    if mode == 12 || state["prs"][number].is_null() {
                        json!([])
                    } else {
                        // Mode 2's review stays on the head that was reviewed before it moved.
                        let head = if mode == 2 {
                            merges.keys().next().unwrap().as_str()
                        } else {
                            state["prs"][number]["head"].as_str().unwrap()
                        };
                        let note = if mode == 11 {
                            "- **Blocker: external must fix.** No answer yet."
                        } else {
                            "No blocker remains from the prior review."
                        };
                        let text = format!(
                            "Independent review · Ready\nReviewed head: {head}\nBase: {}\n\n{note}",
                            base.as_str().unwrap()
                        );
                        json!([{"id":12,"user":{"login":"spilist"},"body":text}])
                    }
                }
                ("GET", p) if p.starts_with("pulls?") => {
                    let branch = p
                        .split_once("head=owner%3A")
                        .unwrap()
                        .1
                        .split('&')
                        .next()
                        .unwrap();
                    json!(find(branch).map(pull).into_iter().collect::<Vec<_>>())
                }
                ("POST", "pulls") => {
                    let request = body();
                    let branch = request["head"].as_str().unwrap();
                    assert!(find(branch).is_none(), "duplicate PR");
                    let number = state["prs"].as_object().unwrap().len() + 1;
                    let head = git(&["rev-parse", &format!("refs/heads/{branch}")]);
                    assert!(merges.contains_key(&head));
                    state["prs"][number.to_string()] =
                        json!({"number":number,"branch":branch,"head":head,"merged":false});
                    save(&state);
                    json!({"number":number})
                }
                ("GET", p) if p.starts_with("pulls/") => pull(&state["prs"][&p[6..]]),
                ("GET", p) if p.starts_with("compare/") => json!({"status":"ahead"}),
                ("PUT", p) if p.ends_with("/merge") => {
                    let number = p.split('/').nth(1).unwrap();
                    let request = body();
                    // Record every request before GitHub's answer or any assertion.
                    writeln!(
                        super::append(&root.join("builtin-merge-attempts")),
                        "{request}"
                    )
                    .unwrap();
                    if mode == 6 {
                        // The head moves after the provider's last check.
                        state["prs"][number]["head"] = scenario["changed"].clone();
                        save(&state);
                    }
                    let pr = &mut state["prs"][number];
                    // As GitHub: a named sha that is no longer the head is refused; without one,
                    // whatever the head now is would merge.
                    if !request["sha"].is_null() && request["sha"] != pr["head"] {
                        eprintln!(
                            "Head branch was modified. Review and try the merge again. (HTTP 409)"
                        );
                        exit(1);
                    }
                    // Count before judging, so a forbidden merge is visible to the test, not just an unknown outcome.
                    if single {
                        fs::File::create_new(root.join("builtin-merge-count"))
                            .unwrap()
                            .write_all(b"1")
                            .unwrap();
                    }
                    assert_eq!(request["sha"], pr["head"]);
                    assert_eq!(request["merge_method"], "merge");
                    assert!(
                        mode == 0,
                        "failed, red, conflict or blocked review must not merge"
                    );
                    assert_eq!(pr["merged"], false, "double merge");
                    let sha = merges[pr["head"].as_str().unwrap()].as_str().unwrap();
                    pr["merged"] = json!(true);
                    save(&state);
                    let tip = scenario["advance"][sha].as_str().unwrap_or(sha);
                    git(&["update-ref", "refs/heads/main", tip]);
                    json!({"merged":true,"sha":sha})
                }
                _ => panic!("unexpected method and path {method} {path}"),
            }
        }
        _ => panic!("unexpected gh arguments {args:?}"),
    };
    println!("{result}");
}

fn projection<'a>(args: &[&'a str]) -> Option<&'a str> {
    let at = args.iter().position(|arg| *arg == "--jq")?;
    Some(args[at + 1])
}

fn flag<'a>(args: &[&'a str], name: &str) -> &'a str {
    args[args.iter().position(|arg| *arg == name).unwrap() + 1]
}
