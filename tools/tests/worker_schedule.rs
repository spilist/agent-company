mod worker_support;

use worker_support::{Fixture, text};

#[test]
fn schedule_generation_is_single_and_has_only_selected_targets() {
    let fixture = Fixture::new();
    let ac = fixture.ac.to_str().unwrap();
    let first = fixture.run(&["--schedule", "--os", "linux", ac, "pi", "agy"], &[]);
    let second = fixture.run(&["--schedule", "--os", "linux", ac, "pi", "agy"], &[]);
    let (out, err) = text(&first);
    assert_eq!(first.status.code(), Some(0), "{out}\n{err}");
    assert_eq!(out, text(&second).0);
    assert!(out.contains("\"pi\" \"agy\""));
    assert!(!out.contains("codex"));
    assert!(out.contains("SuccessExitStatus=75\n"));
    assert_eq!(out.matches("[Service]").count(), 1);
    assert_eq!(out.matches("ExecStart=").count(), 1);
}

#[test]
fn mac_schedule_entry_rejects_codex_and_regenerates_one_plist() {
    let fixture = Fixture::new();
    let ac = fixture.ac.to_str().unwrap();
    let first = fixture.run(&["--schedule", "--os", "macos", ac, "pi", "agy"], &[]);
    let second = fixture.run(&["--schedule", "--os", "macos", ac, "pi", "agy"], &[]);
    let (out, err) = text(&first);
    assert_eq!(first.status.code(), Some(0), "{out}\n{err}");
    assert_eq!(out, text(&second).0);
    assert_eq!(out.matches("<key>Label</key>").count(), 1);
    assert_eq!(out.matches("<key>StartInterval</key>").count(), 1);
    assert!(!out.contains("codex"));
    assert!(!out.contains("SuccessExitStatus"));
    let codex = fixture.run(&["--schedule", "--os", "macos", ac, "pi", "codex"], &[]);
    let (_, err) = text(&codex);
    assert_ne!(codex.status.code(), Some(0));
    assert!(err.contains("macos schedule must not include codex"));
}

#[test]
fn schedule_entry_carries_worker_configuration_without_secrets() {
    let fixture = Fixture::new();
    let ac = fixture.ac.to_str().unwrap();
    let output = fixture.run(
        &["--schedule", "--os", "linux", ac, "pi", "agy"],
        &[
            ("AC_STORE", "/store"),
            ("AC_WORKER_AGENTS", "/agents.json"),
            ("CODEX_HOME", "/codex"),
            ("AC_WORKER_PROFILE_CODEX", "profile"),
            ("OPENGATEWAY_API_KEY", "secret-key"),
        ],
    );
    let (out, err) = text(&output);
    assert_eq!(output.status.code(), Some(0), "{out}\n{err}");
    assert!(out.contains("Environment=\"AC_STORE=/store\""));
    assert!(out.contains("Environment=\"AC_WORKER_AGENTS=/agents.json\""));
    assert!(out.contains("Environment=\"CODEX_HOME=/codex\""));
    assert!(out.contains("Environment=\"AC_WORKER_PROFILE_CODEX=profile\""));
    assert!(!out.contains("secret-key"));
}
