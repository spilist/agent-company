use super::{HostFailure, Kind};
use ra_ap_rustc_lexer::{FrontmatterAllowed, TokenKind, tokenize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

const RUNNERS: [&str; 5] = [
    "bounded",
    "bounded_for",
    "bounded_nested",
    "bounded_nested_limit",
    "bounded_mode",
];
const TOKEN: &str = "ghp_HostOutputSecret0123456789abcdefABCD";

fn significant(source: &str) -> Vec<(TokenKind, &str)> {
    let mut offset = 0;
    let mut tokens = Vec::new();
    for token in tokenize(source, FrontmatterAllowed::No) {
        let text = &source[offset..offset + token.len as usize];
        offset += token.len as usize;
        if !matches!(
            token.kind,
            TokenKind::Whitespace | TokenKind::LineComment { .. } | TokenKind::BlockComment { .. }
        ) {
            tokens.push((token.kind, text));
        }
    }
    tokens
}

fn test_only_attribute(tokens: &[(TokenKind, &str)], at: usize) -> Option<usize> {
    let texts: Vec<&str> = tokens.iter().skip(at).take(7).map(|t| t.1).collect();
    match texts.as_slice() {
        ["#", "[", "cfg", "(", "test", ")", "]"] => Some(at + 7),
        ["#", "[", "test", "]", ..] => Some(at + 4),
        _ => None,
    }
}

fn skip_item(tokens: &[(TokenKind, &str)], mut at: usize) -> usize {
    let mut depth = 0usize;
    while at < tokens.len() {
        match tokens[at].0 {
            TokenKind::OpenBrace => depth += 1,
            TokenKind::CloseBrace => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return at + 1;
                }
            }
            TokenKind::Semi if depth == 0 => return at + 1,
            _ => (),
        }
        at += 1;
    }
    at
}

fn acquisitions(source: &str) -> usize {
    let tokens = significant(source);
    let text = |at: usize| tokens.get(at).map_or("", |t| t.1);
    let (mut at, mut count) = (0, 0);
    while at < tokens.len() {
        if let Some(item) = test_only_attribute(&tokens, at) {
            at = skip_item(&tokens, item);
            continue;
        }
        let ident = tokens[at].0 == TokenKind::Ident;
        let after_dot = at > 0 && text(at - 1) == ".";
        let called = text(at + 1) == "(";
        let name = text(at);
        let captured = after_dot && called && matches!(name, "output" | "wait_with_output");
        let field = after_dot && !called && matches!(name, "stdout" | "stderr");
        let runner = called && text(at.wrapping_sub(1)) != "fn" && RUNNERS.contains(&name);
        if ident && (captured || field || runner) {
            count += 1;
        }
        at += 1;
    }
    count
}

fn test_only(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    matches!(
        name.as_ref(),
        "command_test" | "tests" | "tests.rs" | "command_test.rs"
    ) || name.ends_with("_test.rs")
        || name.ends_with("_tests.rs")
}

fn audit(root: &Path) -> BTreeMap<String, usize> {
    let mut found = BTreeMap::new();
    let mut pending = vec![PathBuf::from(root)];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).expect("read source directory") {
            let path = entry.expect("read source entry").path();
            let relative = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            if test_only(&path) {
                continue;
            }
            if path.is_dir() {
                pending.push(path);
            } else if relative.ends_with(".rs") {
                let count = acquisitions(&fs::read_to_string(&path).expect("read source"));
                if count > 0 {
                    found.insert(relative, count);
                }
            }
        }
    }
    found
}

fn reviewed() -> BTreeMap<String, usize> {
    include_str!("sites.txt")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let mut fields = line.splitn(3, '\t');
            let count = fields.next().unwrap().parse().expect("site count");
            let path = fields.next().expect("site path").to_owned();
            let reason = fields.next().unwrap_or("").trim();
            assert!(
                !reason.is_empty(),
                "{path} needs the reason its output stays on the host"
            );
            (path, count)
        })
        .collect()
}

fn differences(found: &BTreeMap<String, usize>, listed: &BTreeMap<String, usize>) -> Vec<String> {
    let mut paths: Vec<&String> = found.keys().chain(listed.keys()).collect();
    paths.sort();
    paths.dedup();
    paths
        .into_iter()
        .filter(|path| found.get(*path) != listed.get(*path))
        .map(|path| {
            let count = |map: &BTreeMap<String, usize>| map.get(path).copied().unwrap_or(0);
            format!("{path}: {} found, {} reviewed", count(found), count(listed))
        })
        .collect()
}

#[test]
fn controller_code_reads_subprocess_output_only_at_reviewed_sites() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = BTreeMap::new();
    for root in ["workspace", "slots"] {
        for (path, count) in audit(&source.join(root)) {
            found.insert(format!("{root}/{path}"), count);
        }
    }
    let gaps = differences(&found, &reviewed());
    assert!(
        gaps.is_empty(),
        "Route new subprocess output through host_output::HostFailure, or review the site and \
         update host_output/sites.txt with where its output goes:\n{}",
        gaps.join("\n")
    );
}

#[test]
fn every_subprocess_output_form_is_counted_and_lookalikes_are_not() {
    let counted = [
        "let o = Command::new(\"git\").output()?;",
        "let o = child.wait_with_output()?;",
        "let e = String::from_utf8_lossy(&out.stderr);",
        "let s = child\n    .stdout\n    .take();",
        "let b = crate::workspace::landing::bounded_for(command, &[], LIMIT);",
        "let e = child.stderr.as_mut().map(read_tail);",
    ];
    for source in counted {
        assert_eq!(acquisitions(source), 1, "{source}");
    }
    let ignored = [
        "command.stdout(Stdio::piped()).stderr(Stdio::null());",
        "let _ = std::io::stderr().write_all(b\"x\");",
        "// let o = command.output()?;",
        "let s = \"out.stderr and .output()\";",
        "pub(crate) fn bounded_for(command: Command) {}",
        "#[cfg(test)]\nmod tests { fn t() { let _ = c.output(); } }",
        "#[test]\nfn listing() { let _ = c.output(); }",
    ];
    for source in ignored {
        assert_eq!(acquisitions(source), 0, "{source}");
    }
}

#[test]
fn a_new_read_in_a_reviewed_file_or_a_new_file_fails_the_audit() {
    let root = tempfile::tempdir().unwrap();
    let reviewed_file = "let o = git.output()?; parse(&o.stdout);\n";
    fs::write(root.path().join("old.rs"), reviewed_file).unwrap();
    let listed = BTreeMap::from([("old.rs".to_owned(), 2)]);
    assert!(differences(&audit(root.path()), &listed).is_empty());
    let leak = "let detail = String::from_utf8_lossy(&o.stderr);\n";
    fs::write(root.path().join("old.rs"), format!("{reviewed_file}{leak}")).unwrap();
    fs::create_dir(root.path().join("worker")).unwrap();
    fs::write(
        root.path().join("worker/new.rs"),
        "bounded_for(c, &[], d)?;\n",
    )
    .unwrap();
    fs::write(root.path().join("latest.rs"), "let o = c.output()?;\n").unwrap();
    fs::write(
        root.path().join("worker/old_tests.rs"),
        "let o = c.output()?;\n",
    )
    .unwrap();
    assert_eq!(
        differences(&audit(root.path()), &listed),
        [
            "latest.rs: 1 found, 0 reviewed",
            "old.rs: 3 found, 2 reviewed",
            "worker/new.rs: 1 found, 0 reviewed"
        ]
    );
}

#[test]
fn a_failing_child_reaches_shared_text_only_as_step_kind_exit_and_log_name() {
    let dir = tempfile::tempdir().unwrap();
    let logs = dir.path().join("host-output");
    let repo = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status()
        .unwrap();
    assert!(repo.success());
    let output = std::process::Command::new("git")
        .args(["rev-parse", TOKEN])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&output.stdout).contains(TOKEN));
    assert!(String::from_utf8_lossy(&output.stderr).contains(TOKEN));
    let raw = [output.stdout, output.stderr].concat();
    let heading = format!("git rev-parse in {}", dir.path().display());
    let failure = HostFailure::keep(
        &logs,
        "checkpoint lookup",
        output.status.code(),
        &heading,
        &raw,
    );
    let shared = [
        failure.to_string(),
        serde_json::to_string(&failure).unwrap(),
        format!("{failure:?}"),
    ];
    let home = dir.path().to_string_lossy().into_owned();
    for text in &shared {
        assert!(!text.contains(TOKEN) && !text.contains(&home), "{text}");
    }
    let value = serde_json::to_value(&failure).unwrap();
    assert_eq!(value["step"], "checkpoint lookup");
    assert_eq!(value["kind"], "other");
    assert_eq!(value["exit"], 128);
    assert_eq!(value["log"]["state"], "kept");
    let log = value["log"]["name"].as_str().unwrap();
    assert_eq!(
        shared[0],
        format!("checkpoint lookup failed, exit 128; raw output stays on this host as {log}")
    );
    let kept = logs.join(log);
    let text = fs::read_to_string(&kept).unwrap();
    assert!(text.starts_with(&heading) && text.contains(TOKEN), "{text}");
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        fs::metadata(&kept).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        fs::metadata(&logs).unwrap().permissions().mode() & 0o777,
        0o700
    );
}

#[test]
fn a_shared_or_redirected_log_directory_keeps_nothing_and_says_so() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let open = dir.path().join("open");
    fs::create_dir(&open).unwrap();
    fs::set_permissions(&open, fs::Permissions::from_mode(0o755)).unwrap();
    let target = dir.path().join("target");
    fs::create_dir(&target).unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o700)).unwrap();
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let file = dir.path().join("file");
    fs::write(&file, "").unwrap();
    for blocked in [&open, &link, &file] {
        let failure = HostFailure::keep(blocked, "screen build", None, "", TOKEN.as_bytes());
        assert_eq!(
            failure.to_string(),
            "screen build failed; raw output could not be kept on this host"
        );
    }
    assert_eq!(fs::read_dir(&open).unwrap().count(), 0);
    assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
    let quiet = HostFailure::keep(&target, "git merge-base", Some(1), "git merge-base", b"\n");
    assert_eq!(
        quiet.to_string(),
        "git merge-base failed, exit 1; it printed nothing"
    );
    assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
}

#[test]
fn the_host_keeps_only_the_newest_logs() {
    let dir = tempfile::tempdir().unwrap();
    let logs = dir.path().join("host-output");
    let count = || fs::read_dir(&logs).unwrap().count();
    let keep = |n: usize| {
        HostFailure::keep(
            &logs,
            "git show",
            Some(128),
            "",
            format!("fatal: {n}").as_bytes(),
        )
    };
    let first = serde_json::to_value(keep(0)).unwrap()["log"]["name"].clone();
    let old = fs::File::options()
        .write(true)
        .open(logs.join(first.as_str().unwrap()))
        .unwrap();
    old.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1))
        .unwrap();
    fs::write(logs.join("host-output-notes.txt"), "kept by hand").unwrap();
    fs::write(logs.join("host-output-0000.log"), "not generated").unwrap();
    for n in 1..200 {
        keep(n);
    }
    assert_eq!(count(), 202);
    assert!(logs.join(first.as_str().unwrap()).exists());
    keep(200);
    assert_eq!(count(), 202);
    assert!(!logs.join(first.as_str().unwrap()).exists());
    assert!(
        logs.join("host-output-notes.txt").exists() && logs.join("host-output-0000.log").exists()
    );
}

#[test]
fn concurrent_failures_each_get_their_own_log_and_the_cap_holds() {
    let dir = tempfile::tempdir().unwrap();
    let logs = dir.path().join("host-output");
    let names: Vec<String> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..8)
            .map(|worker| {
                let logs = &logs;
                scope.spawn(move || {
                    (0..30)
                        .map(|n| {
                            let raw = format!("fatal: {worker} {n}");
                            let failure =
                                HostFailure::keep(logs, "git fetch", Some(1), "", raw.as_bytes());
                            serde_json::to_value(&failure).unwrap()["log"]["name"]
                                .as_str()
                                .unwrap()
                                .to_owned()
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap())
            .collect()
    });
    let unique: std::collections::BTreeSet<_> = names.iter().collect();
    assert_eq!(unique.len(), 240);
    let left: Vec<_> = fs::read_dir(&logs).unwrap().flatten().collect();
    assert!(left.len() <= 200);
    assert!(
        left.iter()
            .all(|e| e.file_name().to_string_lossy().starts_with("host-output-"))
    );
}

#[test]
fn a_repeated_failure_shares_the_same_text_and_keeps_one_log() {
    let dir = tempfile::tempdir().unwrap();
    let logs = dir.path().join("host-output");
    let keep = |heading: &str| {
        HostFailure::keep(&logs, "git show", Some(128), heading, b"fatal: bad object")
    };
    let (once, again) = (keep("git show x"), keep("git show x"));
    assert_eq!(once.to_string(), again.to_string());
    assert_eq!(fs::read_dir(&logs).unwrap().count(), 1);
    assert_ne!(once.to_string(), keep("git show y").to_string());
}

#[test]
fn a_relative_state_root_keeps_nothing() {
    let failure = HostFailure::keep(
        Path::new("relative/host-output"),
        "git show",
        None,
        "",
        b"x",
    );
    assert_eq!(
        failure.to_string(),
        "git show failed; raw output could not be kept on this host"
    );
    assert!(!Path::new("relative").exists());
}

#[test]
fn an_uncommitted_slot_reading_counts_entries_without_naming_them() {
    let dir = tempfile::tempdir().unwrap();
    let repo = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status()
        .unwrap();
    assert!(repo.success());
    fs::write(dir.path().join(TOKEN), "").unwrap();
    fs::write(dir.path().join("other"), "").unwrap();
    assert!(
        crate::slots::uncommitted(dir.path())
            .unwrap()
            .contains(TOKEN)
    );
    assert_eq!(crate::slots::uncommitted_count(dir.path()).unwrap(), 2);
    let reading = crate::workspace::worker::reclaim::dirty_summary("w", dir.path()).unwrap();
    assert_eq!(
        reading,
        "Worker w ended with 2 uncommitted changes in its slot"
    );
}

#[test]
fn a_failed_slot_git_call_shares_no_stderr_path_or_arguments() {
    let dir = tempfile::Builder::new().prefix(TOKEN).tempdir().unwrap();
    let logs = dir.path().join("logs");
    let absent = dir.path().join("absent");
    let error = crate::slots::git::git_logged(&logs, &absent, &["rev-parse", "--verify", "HEAD"])
        .unwrap_err()
        .to_string();
    assert!(!error.contains(TOKEN), "{error}");
    assert!(error.starts_with("git rev-parse failed, a file or directory was missing, exit 128; raw output stays on this host as host-output-"), "{error}");
    let log = fs::read_dir(&logs).unwrap().next().unwrap().unwrap().path();
    let kept = fs::read_to_string(log).unwrap();
    assert!(
        kept.starts_with("git rev-parse --verify HEAD in ") && kept.contains(TOKEN),
        "{kept}"
    );
}

#[test]
fn failure_kinds_use_the_installer_vocabulary() {
    for (raw, kind) in [
        (
            "fatal: cannot open x: No such file or directory",
            Kind::Missing,
        ),
        ("Permission denied (os error 13)", Kind::Denied),
        ("write failed: No space left on device", Kind::Space),
        ("fork: Cannot allocate memory", Kind::Memory),
        ("fatal: Could not resolve host: github.com", Kind::Network),
        ("error: tests failed", Kind::Other),
    ] {
        assert_eq!(Kind::of(raw), kind, "{raw}");
    }
}
