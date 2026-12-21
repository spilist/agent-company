use super::{Result, command, run};

pub fn launcher_supported(os: &str) -> bool {
    matches!(os, "linux" | "macos")
}

pub fn cases() -> Result {
    assert!(launcher_supported("linux"));
    assert!(launcher_supported("macos"));
    assert!(!launcher_supported("windows"));
    Ok(())
}

pub fn non_linux_build() -> Result {
    run(command("rustup").args(["target", "add", "x86_64-apple-darwin"]))?;
    run(command("cargo").args([
        "check",
        "--locked",
        "--no-default-features",
        "--manifest-path",
        "tools/Cargo.toml",
        "--target-dir",
        "target/xtask-non-linux",
        "--target",
        "x86_64-apple-darwin",
    ]))?;
    for (extra, output) in [
        (&[][..], "isolated.rmeta"),
        (&["--test"][..], "isolation-tests.rmeta"),
    ] {
        run(command("rustc")
            .args([
                "--edition=2024",
                "-Dwarnings",
                "--target",
                "x86_64-apple-darwin",
                "--emit=metadata",
            ])
            .args(extra)
            .args([
                "tools/isolated.rs",
                "-o",
                &format!("target/xtask-non-linux/{output}"),
            ]))?;
    }
    Ok(())
}
