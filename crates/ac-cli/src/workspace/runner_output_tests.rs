use super::landing::{bounded, bounded_for, bounded_nested};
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

fn child(script: &str) -> Command {
    let mut command = Command::new("sh");
    command.args(["-c", script]).arg(TOKEN);
    command
}

type Runner = fn(Command, &[u8], Duration) -> super::Result<Vec<u8>>;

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
    let big = "head -c 70000 /dev/zero | tr '\\0' x; echo \"$0\"";
    let cases = [
        (
            "exit",
            "echo \"$0\"; echo \"$0: Permission denied\" >&2; exit 3",
        ),
        ("timeout", "echo \"$0\"; echo \"$0\" >&2; sleep 5"),
        ("size", big),
    ];
    for (name, run) in runners {
        for (case, script) in cases {
            let error = run(child(script), b"", Duration::from_millis(500))
                .expect_err(&format!("{name} {case} must fail"))
                .to_string();
            assert!(!error.contains(TOKEN), "{name} {case}: {error}");
        }
        let missing = Command::new(format!("/nonexistent/{TOKEN}"));
        let error = run(missing, b"", Duration::from_millis(500))
            .expect_err("a missing program must fail")
            .to_string();
        assert!(!error.contains(TOKEN), "{name} spawn: {error}");
    }
}
