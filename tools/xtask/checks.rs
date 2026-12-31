use super::launch::tools;
use super::phase::phase;
use super::process::{Result, ac, cargo, command, run, slot};
use super::{pins, prepare};

pub fn context() -> Result {
    prepare::own_tools()?;
    context_with(&ac()?)
}

pub fn context_with(binary: &str) -> Result {
    prepare::own_tools()?;
    run(command(binary).args(["conversations", "build-hook"]))
}

pub fn docs() -> Result<String> {
    if slot()? {
        phase("Web dependencies", prepare::web)?;
    }
    let binary = ac()?;
    document_checks(&binary)?;
    Ok(binary)
}

pub fn document_checks(binary: &str) -> Result {
    for args in [
        "sources",
        "check docs .github .agents AGENTS.md README.md crates",
        "check --profile adr",
        "check --profile design docs/design",
        "check --profile files --lengths docs",
        "graph docs .github .agents AGENTS.md README.md crates tools web",
    ] {
        run(command(binary).arg("docs").args(args.split_whitespace()))?;
    }
    run(command("awiki").args(["lint", "-root", ".", "-recursive"]))
}

pub fn structural_checks(hosted: bool) -> Result {
    pins::check_nose(hosted)?;
    cargo(&["shear", "--locked", "--deny-warnings", "."])?;
    cargo(&[
        "deny",
        "--locked",
        "--all-features",
        "check",
        "advisories",
        "sources",
    ])
}

pub fn format_rust() -> Result {
    cargo(&["fmt", "--all", "--", "--check"])?;
    cargo(&[
        "fmt",
        "--manifest-path",
        "tools/Cargo.toml",
        "--",
        "--check",
    ])
}

pub fn tool_tests() -> Result {
    tools("test", &["--no-default-features"])
}

pub fn clippy() -> Result {
    cargo(&[
        "clippy",
        "--locked",
        "--all-targets",
        "--",
        "-D",
        "warnings",
    ])?;
    tools("clippy", &["--", "-D", "warnings"])?;
    tools(
        "clippy",
        &["--test", "worker_update", "--", "-D", "warnings"],
    )?;
    tools(
        "clippy",
        &["--test", "worker_schedule", "--", "-D", "warnings"],
    )
}
