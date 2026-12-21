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
        "{}\n{}\n{}\n{}\n",
        "1".repeat(64),
        u64::MAX,
        "macos",
        fields.canonical()
    );
    assert!(receipt.len() <= 512, "worst receipt is {}", receipt.len());
}
