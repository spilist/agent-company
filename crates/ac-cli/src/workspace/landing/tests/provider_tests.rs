use super::*;
use std::process::Command;

#[test]
fn provider_exit_and_pipe_eof_are_independent() {
    let run = |mode: &str| {
        let mut command = Command::new(crate::process_support::fixture_binary());
        command.arg(mode);
        bounded_diagnostic_for(
            "screen build",
            command,
            &[],
            std::time::Duration::from_secs(2),
            None,
        )
    };
    // An inherited writer keeps the pipe open past the leader's exit.
    let start = std::time::Instant::now();
    assert!(run("inherited").unwrap().is_empty());
    assert!(start.elapsed() < std::time::Duration::from_secs(2));
    // EOF alone must not certify a still-running provider.
    let closed = run("close").unwrap_err().to_string();
    assert!(closed.contains("provider failed"), "{closed}");
    assert!(closed.contains("exit status: 1"), "{closed}");
    let kept = |mode: &str| {
        let error = run(mode).unwrap_err().to_string();
        assert!(!error.contains("dependency"), "{error}");
        crate::host_output::kept_text(&error)
    };
    assert!(kept("diagnostic").contains("missing browser"));
    let diagnostic = kept("diagnostic-tail");
    assert!(
        diagnostic.contains("late dependency failure"),
        "{diagnostic}"
    );
    assert!(diagnostic.contains("stdout-only cause"), "{diagnostic}");
    let observation = crate::workspace::look::safe_observation(
        "access key secret-key was rejected with a control\u{7}character",
        "secret-key",
    );
    assert!(!observation.contains("secret-key"), "{observation}");
    assert!(observation.contains("[redacted]"), "{observation}");
    let output = |size: &str| {
        let mut command = Command::new("head");
        command.args(["-c", size, "/dev/zero"]);
        bounded(command, &[])
    };
    assert_eq!(output("65536").unwrap().len(), 65536);
    assert!(
        output("65537")
            .unwrap_err()
            .to_string()
            .contains("output exceeds limit")
    );
    let derived = |size: &str| {
        let mut command = Command::new("head");
        command.args(["-c", size, "/dev/zero"]);
        bounded_nested_limit(command, &[], std::time::Duration::from_secs(5), 200_000)
    };
    assert_eq!(derived("200000").unwrap().len(), 200_000);
    assert!(
        derived("200001")
            .unwrap_err()
            .to_string()
            .contains("output exceeds limit")
    );
}
