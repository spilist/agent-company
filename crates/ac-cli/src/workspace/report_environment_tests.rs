use super::{choose, produced};
use crate::workspace::verify_environment::{EnvironmentFields, Scope};

fn fields(env: &str) -> EnvironmentFields {
    EnvironmentFields {
        os: "linux".into(),
        arch: "x86_64".into(),
        rustc: "1.100.1".into(),
        cargo: "1.100.1".into(),
        node: "26.14.0".into(),
        npm: "11.21.3".into(),
        lake: "4.36.0".into(),
        playwright: "1.65.2".into(),
        awiki: "0.8.0".into(),
        shear: "1.14.1".into(),
        deny: "0.22.3".into(),
        elan: "4.5.0".into(),
        tlc: "a".repeat(16),
        nose: "b".repeat(16),
        env: env.repeat(16),
        bwrap: "0.6.1".into(),
        strace: "5.16".into(),
        java: "17.0.21.1".into(),
        chromium: "d".repeat(64),
    }
}

const DOCS: &str = "documentation-only scope: changed documents";

fn marker(tree: &str, descriptor: &str) -> String {
    scoped(tree, "full verification", descriptor)
}

fn scoped(tree: &str, scope: &str, descriptor: &str) -> String {
    format!("{tree}\nfingerprint\n123\n{scope}\n{descriptor}\n")
}

/// Cargo's `[env]` table, rustup or a wrapper gives the verifying process variables the reporting
/// CLI never sees, so the two digest different variables in one unchanged checkout.
#[test]
fn a_report_probes_the_address_its_own_verification_recorded() {
    let tree = "1".repeat(40);
    let verifier = fields("c");
    let reporter = fields("e");
    for scope in [Scope::Full, Scope::Docs] {
        assert_ne!(verifier.scope_digest(scope), reporter.scope_digest(scope));
    }
    let expected = produced(
        &marker(&tree, &verifier.canonical()),
        &tree,
        &reporter.canonical(),
    )
    .expect("the verifier's descriptor is adopted");
    let expected = EnvironmentFields::parse(&expected).unwrap();
    for scope in [Scope::Full, Scope::Macos, Scope::Docs] {
        assert_eq!(expected.scope_digest(scope), verifier.scope_digest(scope));
    }
}

#[test]
fn a_marker_is_not_adopted_for_another_tree_or_another_tool_state() {
    let tree = "1".repeat(40);
    let verifier = fields("c");
    let reporter = fields("e").canonical();
    let text = marker(&tree, &verifier.canonical());
    assert_eq!(produced(&text, &"2".repeat(40), &reporter), None);

    // Every field the reporting process observes again must still be what the verifier saw.
    let changes: [fn(&mut EnvironmentFields); 6] = [
        |f| f.rustc = "1.100.2".into(),
        |f| f.cargo = "1.100.2".into(),
        |f| f.playwright = "1.65.3".into(),
        |f| f.chromium = "missing".into(),
        |f| f.os = "macos".into(),
        |f| f.strace = "missing".into(),
    ];
    for change in changes {
        let mut current = fields("e");
        change(&mut current);
        assert_eq!(produced(&text, &tree, &current.canonical()), None);
    }

    // A marker of another shape is ignored, never trusted in part.
    for bad in [
        String::new(),
        format!("{tree}\nfingerprint\n123\nfull verification\n"),
        format!("{text}extra\n"),
        marker(&tree, "os=linux"),
        scoped(&tree, "some other scope", &verifier.canonical()),
    ] {
        assert_eq!(produced(&bad, &tree, &reporter), None);
    }
}

/// A documentation run binds no browser, Lean or isolation tool, so their state at report time
/// neither blocks the report nor is copied from the verifier.
#[test]
fn a_documentation_marker_ignores_what_its_scope_never_ran() {
    let tree = "1".repeat(40);
    let verifier = fields("c");
    let mut reporter = fields("e");
    reporter.chromium = "missing".into();
    reporter.lake = "missing".into();
    reporter.strace = "missing".into();
    let text = scoped(&tree, DOCS, &verifier.canonical());
    let expected = produced(&text, &tree, &reporter.canonical()).expect("adopted");
    let expected = EnvironmentFields::parse(&expected).unwrap();
    assert_eq!(
        expected.scope_digest(Scope::Docs),
        verifier.scope_digest(Scope::Docs)
    );
    assert_eq!(expected.chromium, "missing");
    assert_ne!(
        expected.scope_digest(Scope::Full),
        verifier.scope_digest(Scope::Full)
    );
    // The same reporter under a full marker is a changed environment.
    assert_eq!(
        produced(
            &marker(&tree, &verifier.canonical()),
            &tree,
            &reporter.canonical()
        ),
        None
    );
    // What the documentation scope runs still has to agree, Nose included.
    for change in [
        (|f| f.awiki = "0.8.1".into()) as fn(&mut EnvironmentFields),
        |f| f.nose = "9".repeat(16),
    ] {
        let mut current = fields("e");
        change(&mut current);
        assert_eq!(produced(&text, &tree, &current.canonical()), None);
    }
}

/// Another worktree verified the same tree with other settings and rewrote the shared marker
/// after this one recorded its receipt.
#[test]
fn a_recorded_receipt_for_the_own_observation_outranks_the_shared_marker() {
    let tree = "1".repeat(40);
    let own = fields("e");
    let other = fields("c");
    let text = marker(&tree, &other.canonical());
    let own_digest = own.scope_digest(Scope::Full);
    let chosen = choose(&own.canonical(), Some(&text), &tree, |digest| {
        digest == own_digest
    });
    assert_eq!(chosen, own.canonical());

    // With no receipt of its own the report follows the verification recorded here.
    let chosen = choose(&own.canonical(), Some(&text), &tree, |_| false);
    assert_eq!(
        EnvironmentFields::parse(&chosen)
            .unwrap()
            .scope_digest(Scope::Full),
        other.scope_digest(Scope::Full)
    );
    // No marker, or one that does not apply, leaves the observation as it is.
    assert_eq!(
        choose(&own.canonical(), None, &tree, |_| false),
        own.canonical()
    );
    assert_eq!(
        choose(&own.canonical(), Some(&text), &"2".repeat(40), |_| false),
        own.canonical()
    );
}
