use super::*;

#[test]
fn a_check_that_cannot_start_or_finish_publishes_no_host_path() {
    let token = "ghp_WatchPathSecret0123456789abcdefABCDEF";
    let check = |command: Vec<String>| Check {
        subject: "probe".into(),
        command,
        owner: None,
        notify_main_if_unowned: false,
    };
    let missing = reading(
        &check(vec![format!("/nonexistent/{token}/check")]),
        "https://current",
    );
    assert_eq!(missing["level"], "unknown");
    assert_eq!(
        missing["summary"],
        "The check could not start (entity not found)."
    );
    let dir = tempfile::Builder::new().prefix(token).tempdir().unwrap();
    let slow = dir.path().join("sleep");
    std::os::unix::fs::symlink("/bin/sleep", &slow).unwrap();
    let late = reading(
        &check(vec![slow.display().to_string(), "20".into()]),
        "https://current",
    );
    assert_eq!(
        late["summary"],
        "The check did not finish within 10 seconds."
    );
}

#[test]
fn watch_replaces_a_saved_board_endpoint_with_its_current_endpoint() {
    let check = vec![
        "ac".into(),
        "workspace".into(),
        "terminal-check".into(),
        "https://old.tail.test/agent-company".into(),
        "--settings".into(),
        "/tmp/settings".into(),
    ];
    let current = "https://new.tail.test/agent-company";
    assert_eq!(
        command_with_endpoint(&check, current),
        vec![
            "ac",
            "workspace",
            "terminal-check",
            current,
            "--settings",
            "/tmp/settings",
        ]
    );
    assert!(has_other_endpoint(&check, current));
    assert!(!has_other_endpoint(
        &check,
        "https://old.tail.test/agent-company"
    ));
    assert!(!has_other_endpoint(
        &["ac".into(), "workspace".into(), "terminal-check".into()],
        current
    ));
}

#[test]
fn endpoint_passing_and_abnormal_output_stay_private_by_default() {
    let check = Check {
        subject: "terminal route".into(),
        command: vec![
            "ac".into(),
            "workspace".into(),
            "terminal-check".into(),
            "--settings".into(),
            "/tmp/settings".into(),
        ],
        owner: None,
        notify_main_if_unowned: true,
    };
    assert_eq!(
        command_with_endpoint(&check.command, "https://main.tail.test/agent-company"),
        vec![
            "ac",
            "workspace",
            "terminal-check",
            "https://main.tail.test/agent-company",
            "--settings",
            "/tmp/settings",
        ]
    );
    let concrete = Check {
        command: vec![
            "ac".into(),
            "workspace".into(),
            "terminal-check".into(),
            "https://already".into(),
        ],
        ..check.clone()
    };
    assert_eq!(
        command_with_endpoint(&concrete.command, "https://current"),
        vec!["ac", "workspace", "terminal-check", "https://current"]
    );
    let unrelated = Check {
        subject: "search".into(),
        command: vec![
            "rg".into(),
            "-n".into(),
            "terminal-check".into(),
            "docs".into(),
        ],
        owner: None,
        notify_main_if_unowned: false,
    };
    assert_eq!(
        command_with_endpoint(&unrelated.command, "https://current"),
        unrelated.command
    );
    let secret = "ghp_ArbitraryFailureSecret0123456789abcdef";
    for status in [2, 7, 42, 69] {
        let arbitrary = reading(
            &Check {
                subject: "arbitrary".into(),
                command: vec![
                    "sh".into(),
                    "-c".into(),
                    format!("echo '{secret}'; echo secret-stderr >&2; exit {status}"),
                ],
                owner: None,
                notify_main_if_unowned: false,
            },
            "https://current",
        );
        assert_eq!(arbitrary["level"], "unknown");
        let summary = arbitrary["summary"].as_str().unwrap();
        assert!(!summary.contains(secret), "{summary}");
        assert!(!summary.contains("secret-stderr"), "{summary}");
    }
    let directory = tempfile::tempdir().unwrap();
    let settings = directory.path().join("workspace.env");
    std::fs::write(&settings, "AC_TERMINAL_HOSTS=mac alpha\n").unwrap();
    let check = Check {
        command: vec![
            "ac".into(),
            "workspace".into(),
            "terminal-check".into(),
            "--settings".into(),
            settings.display().to_string(),
        ],
        ..check
    };
    let command = command_with_endpoint(&check.command, "https://main.tail.test/agent-company");
    let endpoint = "https://main.tail.test/agent-company";
    let approved = approved_terminal_diagnostic(
        &command,
        b"mac browser origin and session list: HTTP 503, expected 200 \xe2\x80\x94 could not verify\n",
        endpoint,
    );
    assert_eq!(
        approved.as_deref(),
        Some("mac browser origin and session list: HTTP 503, expected 200 — could not verify")
    );
    assert_eq!(
        approved_terminal_diagnostic(
            &command,
            b"mac public terminal embed and frame policy: HTTP 404, expected 200 \xe2\x80\x94 could not verify\n",
            endpoint,
        )
        .as_deref(),
        Some("mac public terminal embed and frame policy: HTTP 404, expected 200 — could not verify")
    );
    assert_eq!(approved_terminal_diagnostic(&command, b"", endpoint), None);
    assert_eq!(
        approved_terminal_diagnostic(
            &command,
            b"failed at private-dir/secret \xe2\x80\x94 could not verify\n",
            endpoint,
        ),
        None
    );
    assert_eq!(
        approved_terminal_diagnostic(
            &command,
            b"other browser origin and session list \xe2\x80\x94 could not verify\n",
            endpoint,
        ),
        None
    );
    assert_eq!(
        approved_terminal_diagnostic(
            &["sh".into(), "workspace".into(), "terminal-check".into()],
            b"mac browser origin and session list \xe2\x80\x94 could not verify\n",
            endpoint,
        ),
        None
    );
}
