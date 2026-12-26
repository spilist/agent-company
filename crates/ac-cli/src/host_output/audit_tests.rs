use ra_ap_rustc_lexer::{FrontmatterAllowed, TokenKind, tokenize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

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
    let starts = |words: &[&str]| {
        words.len() <= tokens.len() - at && words.iter().zip(&tokens[at..]).all(|(w, t)| *w == t.1)
    };
    let gated = starts(&["#", "[", "test", "]"])
        || starts(&["#", "[", "cfg", "(", "test", ")", "]"])
        || starts(&["#", "[", "cfg", "(", "all", "(", "test", ","]);
    let close = tokens[at..].iter().position(|token| token.1 == "]")?;
    gated.then_some(at + close + 1)
}

fn item_end(tokens: &[(TokenKind, &str)], mut at: usize) -> usize {
    let mut depth = 0usize;
    while at < tokens.len() {
        match tokens[at].1 {
            "{" | "(" | "[" => depth += 1,
            close @ ("}" | ")" | "]") => {
                depth = depth.saturating_sub(1);
                if depth == 0 && close == "}" {
                    return at + 1;
                }
            }
            ";" if depth == 0 => return at + 1,
            _ => (),
        }
        at += 1;
    }
    at
}

pub(crate) fn raw_producers() -> BTreeSet<String> {
    let source = include_str!("../workspace/landing/bounded.rs");
    let tokens = significant(source);
    let mut names = BTreeSet::new();
    let (mut at, mut shared) = (0, false);
    while at < tokens.len() {
        if let Some(item) = test_only_attribute(&tokens, at) {
            at = item_end(&tokens, item);
            continue;
        }
        match tokens[at].1 {
            "pub" => shared = true,
            "struct" if shared => {
                names.insert(tokens[at + 1].1.to_owned());
                shared = false;
            }
            "fn" => {
                let body = tokens[at..].iter().position(|t| t.1 == "{").unwrap();
                let fallible = tokens[at..at + body].iter().any(|t| t.1 == "Result");
                if std::mem::take(&mut shared) && fallible {
                    names.insert(tokens[at + 1].1.to_owned());
                }
            }
            _ => (),
        }
        at += 1;
    }
    names
}

fn acquisitions(source: &str, producers: &BTreeSet<String>) -> Vec<String> {
    let tokens = significant(source);
    let text = |at: usize| tokens.get(at).map_or("", |t| t.1);
    let mut found = Vec::new();
    let (mut at, mut end, mut start) = (0, 0, 0);
    let mut reads = false;
    let mut item = "";
    loop {
        if at >= end && end > 0 {
            if std::mem::take(&mut reads) {
                found.push((item, start, end));
            }
            end = 0;
        }
        if at >= tokens.len() {
            break;
        }
        if let Some(gated) = test_only_attribute(&tokens, at) {
            at = item_end(&tokens, gated);
            continue;
        }
        if text(at) == "use" && end == 0 {
            let stop = item_end(&tokens, at);
            let renamed = (at..stop).any(|i| producers.contains(text(i)) && text(i + 1) == "as");
            if renamed {
                found.push(("use", at, stop));
            }
            at = stop;
            continue;
        }
        if text(at) == "fn"
            && end == 0
            && tokens.get(at + 1).is_some_and(|t| t.0 == TokenKind::Ident)
        {
            (item, start, end) = (text(at + 1), at, item_end(&tokens, at));
            at += 2;
            continue;
        }
        let before = text(at.wrapping_sub(1));
        let name = text(at);
        let field = before == "." && text(at.wrapping_sub(2)) != "."
            || text(at + 1) == ":" && text(at + 2) != ":";
        let reading = tokens[at].0 == TokenKind::Ident
            && match name {
                "output" => matches!(before, "." | ":") && matches!(text(at + 1), "(" | ")" | ","),
                "wait_with_output" => matches!(before, "." | ":"),
                "stdout" | "stderr" => before == "." && text(at + 1) != "(",
                _ => {
                    producers.contains(name)
                        && !field
                        && !matches!(before, "fn" | "struct" | "impl" | "mod" | "let" | "mut")
                        && text(at + 1) != "."
                }
            };
        if reading && end == 0 {
            found.push(("item", at, at + 1));
        }
        reads |= reading && end > 0;
        at += 1;
    }
    let mut found: Vec<String> = found
        .into_iter()
        .map(|(item, from, to)| {
            let code: Vec<&str> = tokens[from..to].iter().map(|t| t.1).collect();
            let digest = crate::storage::digest(code.join(" ").as_bytes());
            format!("{item}:{}", &digest[..8])
        })
        .collect();
    found.sort();
    found
}

fn test_only(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    matches!(
        name.as_ref(),
        "command_test" | "testing" | "tests" | "tests.rs" | "command_test.rs"
    ) || name.ends_with("_test.rs")
        || name.ends_with("_tests.rs")
}

type Sites = BTreeMap<String, Vec<String>>;

fn audit(root: &Path) -> Sites {
    let producers = raw_producers();
    let mut found = Sites::new();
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
                let source = fs::read_to_string(&path).expect("read source");
                let sites = acquisitions(&source, &producers);
                if !sites.is_empty() {
                    found.insert(relative, sites);
                }
            }
        }
    }
    found
}

fn reviewed() -> Sites {
    include_str!("sites.txt")
        .lines()
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            let [path, sites, reason] = fields[..] else {
                panic!("write path, functions and reason: {line}");
            };
            assert!(
                !reason.trim().is_empty(),
                "{path} needs the reason its output stays on the host"
            );
            (
                path.to_owned(),
                sites.split(' ').map(str::to_owned).collect(),
            )
        })
        .collect()
}

fn differences(found: &Sites, listed: &Sites) -> Vec<String> {
    let paths: BTreeSet<&String> = found.keys().chain(listed.keys()).collect();
    paths
        .into_iter()
        .filter(|path| found.get(*path) != listed.get(*path))
        .map(|path| {
            let sites = |map: &Sites| map.get(path).map_or("none".into(), |s| s.join(" "));
            format!("{path}\t{}\treviewed: {}", sites(found), sites(listed))
        })
        .collect()
}

#[test]
fn controller_code_reads_subprocess_output_only_at_reviewed_sites() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = audit(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"));
    for name in ["ac-agents", "ac-docs"] {
        for (path, sites) in audit(&crates.join(name).join("src")) {
            found.insert(format!("{name}/{path}"), sites);
        }
    }
    let gaps = differences(&found, &reviewed());
    assert!(
        gaps.is_empty(),
        "These functions read raw subprocess output and are new or changed since their review. \
         Send a failure through host_output::HostFailure, check that nothing they read reaches \
         a comment, board, decision or notice, then record the functions shown here in \
         host_output/sites.txt:\n{}",
        gaps.join("\n")
    );
}

#[test]
fn every_subprocess_output_form_is_a_site_and_lookalikes_are_not() {
    let producers = raw_producers();
    let sites = |source: &str| acquisitions(source, &producers).len();
    for source in [
        "let o = Command::new(\"git\").output()?;",
        "let o = child.wait_with_output()?;",
        "let e = String::from_utf8_lossy(&out.stderr);",
        "let s = child\n    .stdout\n    .take();",
        "let b = crate::workspace::landing::bounded_for(command, &[], LIMIT);",
        "let b = bounded_diagnostic_for(\"step\", command, &[], LIMIT, None);",
        "let e = child.stderr.as_mut().map(read_tail);",
        "let o = commands.map(Command::output);",
        "let run = bounded_for;",
        "let key = key_text(ac, copy)?;",
        "let tail = BoundedTail::default();",
        "let o = super::bounded(command, &[])?;",
        "let run = Runner { bounded: bounded_for };",
        "let run = Runner { bounded };",
    ] {
        assert_eq!(sites(&format!("fn f() {{ {source} }}")), 1, "{source}");
        assert_eq!(sites(&format!("m! {{ {source} }}")), 1, "{source}");
    }
    assert_eq!(sites("use super::landing::{bounded_for as run};"), 1);
    for source in [
        "fn f() { command.stdout(Stdio::piped()).stderr(Stdio::null()); }",
        "fn f() { let _ = std::io::stderr().write_all(b\"x\"); }",
        "// let o = command.output()?;",
        "fn f() { let s = \"out.stderr and .output()\"; }",
        "pub(crate) fn bounded_for(command: Command) {}",
        "use super::landing::{bounded_for, key_text};",
        "mod bounded;",
        "struct Read { pub bounded: bool }",
        "fn f() { let Read { bounded: _, .. } = read; if read.bounded { wait(); } }",
        "fn f() { let mut bounded = reader.take(9); bounded.read(b)?; }",
        "#[cfg(test)]\nmod tests { fn t() { let _ = c.output(); } }",
        "#[cfg(all(test, unix))]\nmod tests { fn t() { let _ = c.output(); } }",
        "#[test]\nfn listing() -> [u8; 4] { let _ = c.output(); }",
    ] {
        assert_eq!(sites(source), 0, "{source}");
    }
}

#[test]
fn a_new_swapped_or_republished_read_fails_the_audit() {
    let root = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| fs::write(root.path().join(name), text).unwrap();
    let reviewed = "fn ids() -> [u8; 2] {\n    let o = git.output()?;\n    parse(&o.stdout)\n}\n";
    write("old.rs", reviewed);
    let listed = audit(root.path());
    assert!(listed["old.rs"].len() == 1 && listed["old.rs"][0].starts_with("ids:"));
    let changed = || {
        let gaps = differences(&audit(root.path()), &listed);
        let names = gaps
            .iter()
            .map(|gap| gap.split('\t').next().unwrap().to_owned());
        names.collect::<Vec<_>>()
    };
    write(
        "old.rs",
        &format!(
            "fn plain() {{}}\n{}",
            reviewed.replace("    ", "  // note\n  ")
        ),
    );
    assert!(changed().is_empty());
    for (old, new) in [
        ("parse(&o.stdout)", "share(&o.stderr)"),
        ("parse(&o.stdout)", "let id = parse(&o.stdout); share(&id)"),
        ("git.output()", "gh.output()"),
    ] {
        write("old.rs", &reviewed.replace(old, new));
        assert_eq!(changed(), ["old.rs"], "{new}");
    }
    write("old.rs", reviewed);
    fs::create_dir(root.path().join("worker")).unwrap();
    write("worker/new.rs", "fn f() { bounded_for(c, &[], d)?; }\n");
    write("latest.rs", "fn f() { let o = c.output()?; }\n");
    write("worker/old_tests.rs", "fn f() { let o = c.output()?; }\n");
    assert_eq!(changed(), ["latest.rs", "worker/new.rs"]);
}

pub(crate) fn kept_text(message: &str) -> String {
    let (_, name) = message
        .split_once("raw output stays on this host as ")
        .expect(message);
    let name = name.split_inclusive(".log").next().unwrap();
    std::fs::read_to_string(ac_agents::host_output::directory().join(name)).unwrap()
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
