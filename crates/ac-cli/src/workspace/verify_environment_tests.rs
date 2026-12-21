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
