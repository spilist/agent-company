#![allow(dead_code)]
use super::EnvironmentFields;

#[test]
fn descriptor_round_trips_and_rejects_arbitrary_hex() {
    let fields = EnvironmentFields {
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
        env: "c".repeat(16),
        bwrap: "0.6.1".into(),
        strace: "5.16".into(),
        java: "17.0.21.1".into(),
        chromium: "d".repeat(64),
    };
    let text = fields.canonical();
    assert_eq!(EnvironmentFields::parse(&text).unwrap(), fields);
    assert!(EnvironmentFields::parse(&"a".repeat(64)).is_err());
    assert!(EnvironmentFields::parse(&text.replace("x86_64", "x86_64 ")).is_err());
}

#[test]
fn descriptor_worst_case_stays_within_the_carried_receipt_bound() {
    let long = "a".repeat(12);
    let fields = EnvironmentFields {
        os: long.clone(),
        arch: long.clone(),
        rustc: long.clone(),
        cargo: long.clone(),
        node: long.clone(),
        npm: long.clone(),
        lake: long.clone(),
        playwright: long.clone(),
        awiki: long.clone(),
        shear: long.clone(),
        deny: long.clone(),
        elan: long.clone(),
        tlc: "b".repeat(16),
        nose: "c".repeat(16),
        env: "d".repeat(16),
        bwrap: long.clone(),
        strace: long,
        java: "e".repeat(12),
        chromium: "f".repeat(64),
    };
    let receipt = format!(
        "{}\n{}\n{}\n",
        "1".repeat(64),
        fields.scope_digest(super::Scope::Macos),
        u64::MAX
    );
    assert!(receipt.len() <= 512, "worst receipt is {}", receipt.len());
}

#[test]
fn real_tool_outputs_yield_canonical_version_tokens() {
    assert_eq!(
        super::token_from_output("shear", "Version: 1.14.1\n", 12),
        "1.14.1"
    );
    assert_eq!(
        super::token_from_output("deny", "cargo-deny 0.22.3\n", 12),
        "0.22.3"
    );
    assert_eq!(
        super::token_from_output("elan", "elan 4.5.0 (36ddaff58 2026-11-30)\n", 12),
        "4.5.0"
    );
    assert_eq!(
        super::token_from_output("strace", "strace -- version 5.16\n", 12),
        "5.16"
    );
    assert_eq!(
        super::token_from_output("java", "openjdk version \"17.0.21.1\" 2026-11-17\n", 12),
        "17.0.21.1"
    );
    assert!(super::parse_pins(
        "[toolchain]\nchannel = \"1.100.1\"\n",
        None,
        "26.14.0\n",
        None,
        "pub const AWIKI: &str = \"0.8.0\";\npub const SHEAR: &str = \"1.14.1\";\npub const DENY: &str = \"0.22.3\";\npub const ELAN: &str = \"4.5.0\";\nconst TLC_SHA: &str = \"936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88\";",
    ).is_ok());
}

/// Names rustup and Cargo add for a child process, measured by running one probe binary from the
/// shell, through `cargo run` and through `cargo test`.
fn launcher_added(name: &str) -> bool {
    matches!(
        name,
        "CARGO"
            | "CARGO_HOME"
            | "CARGO_MANIFEST_DIR"
            | "CARGO_MANIFEST_PATH"
            | "LD_LIBRARY_PATH"
            | "DYLD_FALLBACK_LIBRARY_PATH"
            | "RUSTUP_HOME"
            | "RUSTUP_TOOLCHAIN"
            | "RUST_RECURSION_COUNT"
            | "SSL_CERT_DIR"
            | "SSL_CERT_FILE"
    ) || name.starts_with("CARGO_PKG_")
}

#[test]
fn producer_under_cargo_and_standalone_cli_share_the_environment_digest() {
    use super::verify_observe::env_digest;
    let pair = |k: &str, v: &str| (k.to_owned(), v.to_owned());
    let shell = vec![pair("LANG", "C.UTF-8"), pair("HOME", "/fixture/worker")];
    let mut producer = shell.clone();
    for name in [
        "CARGO",
        "CARGO_HOME",
        "CARGO_MANIFEST_DIR",
        "CARGO_MANIFEST_PATH",
        "CARGO_PKG_NAME",
        "CARGO_PKG_VERSION",
        "LD_LIBRARY_PATH",
        "DYLD_FALLBACK_LIBRARY_PATH",
        "RUSTUP_HOME",
        "RUSTUP_TOOLCHAIN",
        "RUST_RECURSION_COUNT",
        "SSL_CERT_DIR",
        "SSL_CERT_FILE",
    ] {
        assert!(launcher_added(name));
        producer.push(pair(name, "set-by-the-launcher"));
    }
    let digest = env_digest(shell.clone().into_iter());
    assert_eq!(env_digest(producer.into_iter()), digest);

    // What can change a result still changes the address.
    for (name, value) in [
        ("RUSTFLAGS", "-Cdebug-assertions=off"),
        ("CARGO_ENCODED_RUSTFLAGS", "-Copt-level=3"),
        ("RUSTC_WRAPPER", "wrapper"),
        ("CARGO_BUILD_RUSTFLAGS", "-Copt-level=3"),
        ("CARGO_PROFILE_DEV_DEBUG", "0"),
        ("CI", "true"),
        ("LANG", "ko_KR.UTF-8"),
    ] {
        let mut changed: Vec<_> = shell.iter().filter(|(k, _)| k != name).cloned().collect();
        changed.push(pair(name, value));
        assert_ne!(env_digest(changed.into_iter()), digest, "{name}");
    }

    // The real variables of this test process, which Cargo started.
    let real: Vec<(String, String)> = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .collect();
    let standalone = real.iter().filter(|(k, _)| !launcher_added(k)).cloned();
    assert_eq!(env_digest(real.clone().into_iter()), env_digest(standalone));
}

#[test]
fn tools_resolve_alike_with_and_without_the_launcher_path() {
    use super::verify_observe::observation_paths;
    use std::path::{Path, PathBuf};
    let root = Path::new("/checkout");
    let home = Some(PathBuf::from("/fixture/worker"));
    let paths = |list: &[&str]| list.iter().map(PathBuf::from).collect::<Vec<_>>();
    // Standalone CLI: no CARGO_HOME, and a PATH that rustup never touched.
    assert_eq!(
        observation_paths(root, home.clone(), None, "/usr/bin".into()),
        paths(&[
            "/checkout/.tools/bin",
            "/fixture/worker/.elan/bin",
            "/usr/bin",
            "/fixture/worker/.cargo/bin"
        ])
    );
    // Producer: rustup set CARGO_HOME and prepended its bin directory. What PATH resolves keeps
    // the order verification ran with; only the first directory holding a tool matters.
    assert_eq!(
        observation_paths(
            root,
            home.clone(),
            Some("/fixture/worker/.cargo".into()),
            "/fixture/worker/.cargo/bin:/usr/bin".into(),
        ),
        paths(&[
            "/checkout/.tools/bin",
            "/fixture/worker/.elan/bin",
            "/fixture/worker/.cargo/bin",
            "/usr/bin",
            "/fixture/worker/.cargo/bin"
        ])
    );
    // An empty CARGO_HOME is unset, and a set one wins over the default.
    assert_eq!(
        observation_paths(root, home.clone(), Some("".into()), "".into()).last(),
        Some(&PathBuf::from("/fixture/worker/.cargo/bin"))
    );
    assert_eq!(
        observation_paths(root, home, Some("/opt/cargo".into()), "".into()).last(),
        Some(&PathBuf::from("/opt/cargo/bin"))
    );
}

/// The documentation scope runs Nose in its structural checks, so another Nose build is another
/// environment there too.
#[test]
fn every_scope_binds_the_nose_build_it_runs() {
    let text = [
        "os=linux",
        "arch=x86_64",
        "rustc=1.100.1",
        "cargo=1.100.1",
        "node=26.14.0",
        "npm=11.21.3",
        "lake=4.36.0",
        "playwright=1.65.2",
        "awiki=0.8.0",
        "shear=1.14.1",
        "deny=0.22.3",
        "elan=4.5.0",
        "tlc=aaaaaaaaaaaaaaaa",
        "nose=bbbbbbbbbbbbbbbb",
        "env=cccccccccccccccc",
        "bwrap=0.6.1",
        "strace=5.16",
        "java=17.0.21.1",
    ]
    .join(";")
        + ";chromium="
        + &"d".repeat(64);
    let first = EnvironmentFields::parse(&text).unwrap();
    let mut second = first.clone();
    second.nose = "9".repeat(16);
    for scope in [super::Scope::Full, super::Scope::Macos, super::Scope::Docs] {
        assert_ne!(first.scope_digest(scope), second.scope_digest(scope));
        assert!(!first.same_for(&second, scope));
    }
    // Unrun inputs stay outside the documentation scope.
    let mut browser = first.clone();
    browser.chromium = "missing".into();
    assert_eq!(
        first.scope_digest(super::Scope::Docs),
        browser.scope_digest(super::Scope::Docs)
    );
}

#[test]
fn the_recorded_compiler_is_the_one_cargo_is_told_to_run() {
    use super::verify_observe::compiler;
    assert_eq!(compiler(None), "rustc");
    assert_eq!(compiler(Some("".into())), "rustc");
    assert_eq!(
        compiler(Some("/opt/other/rustc".into())),
        "/opt/other/rustc"
    );
}
