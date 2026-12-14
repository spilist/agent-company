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

pub fn run(kind: &str, dir: &Path, args: &[&str]) {
    match kind {
        "github-issues" => return issue(dir, flag(args, "--method")),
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
        let (verdict, basis) = match mode {
            8 => ("blocker", "diff shows intent not observed claim"),
            9 => exit(1),
            10 => return println!("not json"),
            _ => ("pass", "fake reviewer observed diff and evidence"),
        };
        return println!(
            "{}",
            json!({"verdict":verdict,"detail":format!("fake reviewer {verdict}"),
            "conditions":[{"condition":"fake condition","verdict":verdict,"basis":basis}]})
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
        ["run", "view", id, ..] => match (mode, *id) {
            (_, "999") => json!({"jobs":[]}),
            (1 | 3, _) => {
                json!({"jobs":[{"name":if mode==1{"run tests"}else{"runner"},"conclusion":"failure"}]})
            }
            _ => json!({"jobs":[]}),
        },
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
                if single {
                    assert_eq!(state["prs"]["1"]["head"], head);
                    if mode == 2 {
                        state["prs"]["1"]["head"] = scenario["changed"].clone();
                        save(&state);
                    }
                }
                let first = if single {
                    merges.keys().next().unwrap().as_str()
                } else {
                    assert!(merges.contains_key(head));
                    head
                };
                let mut runs = json!([{"headSha":first,"status":"completed","conclusion":"success","databaseId":10,"workflowDatabaseId":1}]);
                if single {
                    let conclusion = match mode {
                        1 => "failure",
                        3 if state["reruns"] == 0 => "cancelled",
                        _ => "success",
                    };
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
                    if matches!(mode, 9 | 12) || state["prs"][number].is_null() {
                        json!([])
                    } else {
                        let head = state["prs"][number]["head"].as_str().unwrap();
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
                    let pr = &mut state["prs"][p.split('/').nth(1).unwrap()];
                    let request = body();
                    assert_eq!(request["sha"], pr["head"]);
                    assert_eq!(request["merge_method"], "merge");
                    if mode == 6 || mode == 7 && pr["head"] != scenario["changed"] {
                        if mode == 7 {
                            pr["head"] = scenario["changed"].clone();
                        }
                        save(&state);
                        eprintln!(
                            "{}",
                            if mode == 6 {
                                "Method Not Allowed (HTTP 405)"
                            } else {
                                "Conflict (HTTP 409)"
                            }
                        );
                        exit(1);
                    }
                    assert!(
                        matches!(mode, 0 | 3),
                        "failed, red, conflict or changed CI must not merge"
                    );
                    assert_eq!(pr["merged"], false, "double merge");
                    if single {
                        fs::File::create_new(root.join("builtin-merge-count"))
                            .unwrap()
                            .write_all(b"1")
                            .unwrap();
                    }
                    let sha = merges[pr["head"].as_str().unwrap()].as_str().unwrap();
                    pr["merged"] = json!(true);
                    save(&state);
                    git(&["update-ref", "refs/heads/main", sha]);
                    json!({"merged":true,"sha":sha})
                }
                _ => panic!("unexpected method and path {method} {path}"),
            }
        }
        _ => panic!("unexpected gh arguments {args:?}"),
    };
    println!("{result}");
}

fn flag<'a>(args: &[&'a str], name: &str) -> &'a str {
    args[args.iter().position(|arg| *arg == name).unwrap() + 1]
}
