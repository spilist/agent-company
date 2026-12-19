use super::{Result, command, run};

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
    ]))
}
