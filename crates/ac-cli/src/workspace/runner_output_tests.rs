use super::super::landing::{bounded, bounded_for, bounded_nested};
use ra_ap_rustc_lexer::{FrontmatterAllowed, TokenKind, tokenize};
use std::{collections::BTreeSet, process::Command, time::Duration};

const TOKEN: &str = "ghp_RunnerOutputSecret0123456789abcdefAB";
const COVERED: [&str; 4] = ["bounded", "bounded_for", "bounded_nested", "bounded_mode"];

fn defined_runners() -> BTreeSet<String> {
    let source = include_str!("landing/bounded.rs");
    let mut offset = 0;
    let mut words = Vec::new();
    for token in tokenize(source, FrontmatterAllowed::No) {
        let text = &source[offset..offset + token.len as usize];
        offset += token.len as usize;
        if !matches!(
            token.kind,
            TokenKind::Whitespace | TokenKind::LineComment { .. } | TokenKind::BlockComment { .. }
        ) {
            words.push(text);
        }
    }
    words
        .windows(6)
        .filter(|w| w[..5] == ["pub", "(", "crate", ")", "fn"])
        .map(|w| w[5].to_owned())
        .collect()
}

struct Children {
    dir: tempfile::TempDir,
}

impl Children {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let repo = Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir.path())
            .status()
            .unwrap();
        assert!(repo.success());
        let flood = format!("{}{TOKEN}\n", "x".repeat(70_000));
        std::fs::write(dir.path().join("flood"), flood).unwrap();
        std::fs::write(dir.path().join("line"), format!("{TOKEN}\n")).unwrap();
        Self { dir }
    }

    fn case(&self, case: &str) -> Command {
        let (program, args): (&str, Vec<&str>) = match case {
            "exit" => ("git", vec!["rev-parse", TOKEN]),
            "timeout" => ("tail", vec!["-f", "line"]),
            "size" => ("cat", vec!["flood"]),
            _ => (TOKEN, vec![]),
        };
        let mut command = Command::new(if case == "spawn" {
            format!("/nonexistent/{program}")
        } else {
            program.to_owned()
        });
        command.args(args).current_dir(self.dir.path());
        command
    }
}

type Runner = fn(Command, &[u8], Duration) -> super::super::Result<Vec<u8>>;

#[test]
fn every_landing_runner_has_a_raw_output_case() {
    let covered: BTreeSet<String> = COVERED.iter().map(|name| (*name).to_owned()).collect();
    assert_eq!(
        defined_runners(),
        covered,
        "Give each runner in landing/bounded.rs a case below; its errors must keep child output \
         on the host through host_output::HostFailure"
    );
}

#[test]
fn landing_runner_errors_carry_no_child_output() {
    let short: Runner = |command, input, _| bounded(command, input);
    let runners: [(&str, Runner); 3] = [
        ("bounded", short),
        ("bounded_for", bounded_for),
        ("bounded_nested", bounded_nested),
    ];
    let children = Children::new();
    let leaked = Command::new("git")
        .args(["rev-parse", TOKEN])
        .current_dir(children.dir.path())
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&leaked.stdout).contains(TOKEN));
    assert!(String::from_utf8_lossy(&leaked.stderr).contains(TOKEN));
    for (name, run) in runners {
        for case in ["exit", "timeout", "size", "spawn"] {
            let error = run(children.case(case), b"", Duration::from_millis(500))
                .expect_err(&format!("{name} {case} must fail"))
                .to_string();
            assert!(!error.contains(TOKEN), "{name} {case}: {error}");
        }
    }
}
