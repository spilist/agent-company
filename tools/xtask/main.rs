//! Local and hosted build entry point. Run from the checkout root.
mod ci;
mod ci_isolation;
mod docscope;
mod formal;
mod generated;
mod hook;
#[path = "../../.agents/skills/relieve/receiver.rs"]
mod main_receiver;
mod overlord;
mod phase;
use phase::phase;
mod pins;
mod platform;
#[path = "../prepare.rs"]
mod prepare;
mod reuse;
mod verify;
#[path = "../../crates/ac-cli/src/workspace/verify_environment.rs"]
mod verify_environment;
mod verify_run;
mod web;

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

fn command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    let lease_fd = verify_run::lease_fd();
    if lease_fd >= 0 {
        cmd.env("AC_VERIFY_LEASE_FD", lease_fd.to_string());
    }
    for key in env::vars_os().map(|(key, _)| key) {
        if key == "CARGO_MANIFEST_DIR"
            || key == "CARGO_MANIFEST_PATH"
            || key.as_encoded_bytes().starts_with(b"CARGO_PKG_")
        {
            cmd.env_remove(key);
        }
    }
    let mut paths = vec![env::current_dir().unwrap().join(".tools/bin")];
    if let Some(home) = env::var_os("HOME") {
        paths.push(PathBuf::from(home).join(".elan/bin"));
    }
    paths.extend(env::split_paths(&env::var_os("PATH").unwrap_or_default()));
    cmd.env("PATH", env::join_paths(paths).unwrap());
    cmd
}

fn run(cmd: &mut Command) -> Result {
    let status = cmd
        .status()
        .map_err(|e| format!("{:?}: {e}", cmd.get_program()))?;
    if !status.success() {
        return Err(format!(
            "{:?} {:?} failed with {status}",
            cmd.get_program(),
            cmd.get_args()
        )
        .into());
    }
    Ok(())
}
fn output(cmd: &mut Command) -> Result<String> {
    let out = cmd
        .output()
        .map_err(|e| format!("{:?}: {e}", cmd.get_program()))?;
    if !out.status.success() {
        return Err(format!(
            "{:?}: {}",
            cmd.get_program(),
            String::from_utf8_lossy(&out.stderr)
        )
        .into());
    }
    Ok(String::from_utf8(out.stdout)?.trim_end().to_owned())
}
fn git(args: &[&str]) -> Result<String> {
    output(command("git").args(args))
}
fn cargo(args: &[&str]) -> Result {
    run(command("cargo").args(args))
}
fn context() -> Result {
    prepare::own_tools()?;
    run(command(&ac()?).args(["conversations", "build-hook"]))
}

fn context_with(binary: &str) -> Result {
    prepare::own_tools()?;
    run(command(binary).args(["conversations", "build-hook"]))
}

// Invoking via cargo run would pass AC package metadata to nested Cargo
// builds and invalidate dependencies that track those environment variables.
fn ac() -> Result<String> {
    let build = output(command("cargo").args([
        "build",
        "--locked",
        "--quiet",
        "--bin",
        "ac",
        "--message-format=json-render-diagnostics",
    ]))?;
    let mut binary = None;
    for line in build.lines() {
        let artifact: serde_json::Value = serde_json::from_str(line)?;
        if artifact["reason"] == "compiler-artifact" && artifact["target"]["name"] == "ac" {
            binary = artifact["executable"].as_str().map(str::to_owned);
        }
    }
    binary.ok_or_else(|| "Cargo did not report the ac executable".into())
}

fn slot() -> Result<bool> {
    Ok(git(&["rev-parse", "--absolute-git-dir"])?
        != git(&["rev-parse", "--path-format=absolute", "--git-common-dir"])?)
}
fn docs() -> Result<String> {
    if slot()? {
        phase("Web dependencies", prepare::share)?;
    }
    let binary = ac()?;
    for args in [
        "sources",
        "check docs .github .agents AGENTS.md README.md crates/ac-cli/src",
        "check --profile adr",
        "check --profile design docs/design",
        "check --profile files --lengths docs",
        "graph docs .github AGENTS.md README.md crates/ac-cli/src",
    ] {
        run(command(&binary).arg("docs").args(args.split_whitespace()))?;
    }
    run(command("awiki").args(["lint", "-root", ".", "-recursive"]))?;
    Ok(binary)
}

fn structural_checks(hosted: bool) -> Result {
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
fn helper(name: &str) -> Result {
    let launcher = name.starts_with("isolat");
    if launcher && !platform::launcher_supported(env::consts::OS) {
        return Err(format!("Unsupported launcher host {}", env::consts::OS).into());
    }
    if name == "isolated" {
        helper("test-output")?;
    }
    let tests = name == "isolation-tests";
    let source = format!("tools/{}.rs", if tests { "isolated" } else { name });
    let dest = format!("target/{name}");
    fs::create_dir_all("target")?;
    let mut inputs = vec![
        source.as_str(),
        "rust-toolchain.toml",
        "tools/isolated/portable.rs",
    ];
    if tests {
        inputs.extend([
            "tools/isolated/tests.rs",
            "tools/isolated/portable_tests.rs",
        ]);
    }
    if let Ok(built) = fs::metadata(&dest).and_then(|m| m.modified())
        && inputs.iter().all(|p| {
            fs::metadata(p)
                .and_then(|m| m.modified())
                .is_ok_and(|m| m <= built)
        })
    {
        return Ok(());
    }
    run(command("rustc").args([
        "--edition=2024",
        "-Dwarnings",
        if tests { "--test" } else { "-O" },
        &source,
        "-o",
        &dest,
    ]))
}
fn isolation(hosted: bool) -> Result {
    helper("isolated")?;
    helper("isolation-tests")?;
    run(command("rustfmt").args([
        "--edition",
        "2024",
        "--check",
        "tools/isolated.rs",
        "tools/test-output.rs",
        "tools/landing-fixture.rs",
    ]))?;
    run(command("target/isolation-tests").arg("--test-threads=4"))?;
    if !cfg!(target_os = "linux") && !hosted {
        eprintln!(
            "Isolation proof deferred to Linux CI: bubblewrap read-only / and strace are unavailable on {}",
            env::consts::OS
        );
    }
    Ok(())
}
fn suite(program: &str, hosted: bool) -> Result<Command> {
    if hosted && env::var("GITHUB_ACTIONS").as_deref() != Ok("true") {
        return Err("Direct test execution requires GitHub Actions".into());
    }
    helper("isolated")?;
    let mut cmd = command(
        env::current_dir()?
            .join("target/isolated")
            .to_str()
            .ok_or("Invalid checkout path")?,
    );
    cmd.arg(program);
    Ok(cmd)
}

fn rust_tests(args: &[&str], hosted: bool) -> Result {
    run(rust_suite(hosted)?.args(args))
}

fn rust_suite(hosted: bool) -> Result<Command> {
    phase("Landing test fixture build", || {
        tools("build", &["--bin", "landing-fixture"])
    })?;
    test_command(hosted, &[])
}
fn test_command(hosted: bool, wrapper: &[&str]) -> Result<Command> {
    if hosted && env::var("GITHUB_ACTIONS").as_deref() != Ok("true") {
        return Err("Direct test execution requires GitHub Actions".into());
    }
    helper("isolated")?;
    let mut cmd = command("cargo");
    cmd.args(["test", "--locked"]);
    let version = output(command("rustc").arg("-vV"))?;
    let host = version
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .ok_or("No Rust host")?;
    let path = env::current_dir()?.join("target/isolated");
    let mut runner = vec![path.to_str().ok_or("Invalid checkout path")?];
    runner.extend_from_slice(wrapper);
    let runner = serde_json::to_string(&runner)?;
    cmd.args([
        "--target",
        host,
        "--config",
        &format!("target.{host}.runner={runner}"),
    ]);
    let threads = env::var("RUST_TEST_THREADS").unwrap_or_else(|_| "6".into());
    cmd.env("RUST_TEST_THREADS", threads);
    Ok(cmd)
}
fn tools(action: &str, args: &[&str]) -> Result {
    run(command("cargo")
        .arg(action)
        .args([
            "--locked",
            "--manifest-path=tools/Cargo.toml",
            "--target-dir=target/xtask",
        ])
        .args(args))
}
fn format_rust() -> Result {
    cargo(&["fmt", "--all", "--", "--check"])?;
    cargo(&[
        "fmt",
        "--manifest-path",
        "tools/Cargo.toml",
        "--",
        "--check",
    ])
}
fn clippy() -> Result {
    cargo(&[
        "clippy",
        "--locked",
        "--all-targets",
        "--",
        "-D",
        "warnings",
    ])?;
    tools("clippy", &["--", "-D", "warnings"])
}

fn together(first: impl FnOnce() -> Result, second: impl FnOnce() -> Result + Send) -> Result {
    std::thread::scope(|scope| {
        let other = scope.spawn(second);
        first().and(other.join().expect("Verification worker"))
    })
}

fn verify_suites(local_ac: Option<&str>) -> Result {
    let hosted = local_ac.is_none();
    let hooks = || {
        main_receiver::cases()?;
        phase("Hook tests", || hook::test(hosted))
    };
    let rust = || phase("Rust tests", || rust_tests(&[], hosted));
    let daemon = || phase("Native daemon", || overlord::prepare(hosted));
    if let Some(binary) = local_ac {
        phase("CI plan self-test", ci::local_cases)?;
        let models = || phase("TLC models and broken variants", formal::models);
        let checks = || {
            hooks()?;
            phase("Context hook", || context_with(binary))?;
            phase("Clippy", clippy)?;
            web::checks_with(binary)
        };
        let browser = || web::playwright(false);
        let cpus = std::thread::available_parallelism().map_or(0, |n| n.get() as u64);
        let threads = generated::parallel_rust(cpus);
        if generated::overlap_suites(env::var_os("RUST_TEST_THREADS").is_some(), threads) {
            // TLC reads checked-in models and has private scratch space per JVM.
            together(checks, models)?;
            let suite = || run(rust_suite(false)?.env("RUST_TEST_THREADS", threads.to_string()));
            together(|| phase("Rust tests", suite), browser)?;
        } else {
            models()?;
            checks()?;
            rust()?;
            browser()?;
        }
        daemon()?;
    } else {
        hooks()?;
        // Separate Cargo workspaces. Only the ignored seat tests below need both builds.
        together(rust, daemon)?;
    }
    phase("Native worker observers", || overlord::observers(hosted))
}

fn verify_docs(hosted: bool) -> Result<String> {
    let binary = phase("Documentation", docs)?;
    run(command(&binary)
        .args(["company", "describe", "--json"])
        .stdout(Stdio::null()))?;
    phase("Structural checks", || structural_checks(hosted))?;
    Ok(binary)
}

fn clean_tree() -> Option<String> {
    if git(&["status", "--porcelain"]).ok()?.is_empty() {
        git(&["rev-parse", "HEAD^{tree}"]).ok()
    } else {
        None
    }
}

fn verify_local() -> Result {
    phase("Isolation", || isolation(false))?;
    let slot = slot()?;
    if slot {
        prepare::own_tools()?;
        prepare::tools_share()?;
    }
    phase("Rust format", format_rust)?;
    phase("Doctor", pins::doctor)?;
    let binary = verify_docs(false)?;
    phase("Lean", formal::build)?;
    phase("Generated freshness", || formal::each("check-generated"))?;
    verify_suites(Some(&binary))?;
    if !cfg!(target_os = "linux") {
        eprintln!("Passed {}", reuse::full_scope());
    }
    Ok(())
}

fn main() -> Result {
    let argv: Vec<_> = env::args().collect();
    if hook::invoked(&argv) {
        return hook::guard();
    }
    if reuse::fixture(&argv) {
        return Ok(());
    }
    let args: Vec<_> = argv[1..].iter().map(String::as_str).collect();
    phase::report(|| dispatch(&args))
}

fn dispatch(args: &[&str]) -> Result {
    if let Some(result) = ci::meta(args) {
        return result;
    }
    match args {
        [] | ["verify"] => verify::run(),
        ["test", domain] => formal::focused(domain.strip_prefix("D=").unwrap_or(domain)),
        ["rust-test", args @ ..] => rust_tests(args, false),
        ["isolation-test"] => isolation(false),
        ["isolated"] => helper("isolated"),
        ["hook-test"] => hook::test(false),
        ["self-test"] => hook::cases(),
        ["main-receiver-test"] => main_receiver::cases(),
        ["main-receiver", args @ ..] => main_receiver::operator(args),
        ["hooks"] => hook::install(),
        ["pre-commit", _] => hook::guard(),
        ["context-hook-build"] => context(),
        ["bootstrap-tools"] => pins::bootstrap(),
        ["archives"] => pins::archives(),
        ["bootstrap"] => {
            pins::nose()?;
            hook::install()?;
            pins::bootstrap()?;
            prepare::web()?;
            web::browser(&["install", "chromium"])?;
            context()
        }
        ["install", prefix @ ..] if prefix.len() <= 1 => {
            pins::nose()?;
            let mut cmd = command("cargo");
            cmd.args(["install", "--locked", "--path", "crates/ac-cli"]);
            if let Some(root) = prefix.first() {
                cmd.args(["--root", root]);
            }
            run(&mut cmd)
        }
        ["overlord-web"] => overlord::dashboard(),
        ["overlord-build"] => overlord::build(),
        ["install-overlord", prefix @ ..] if prefix.len() <= 1 => {
            overlord::stage(prefix.first().copied())
        }
        ["worker-observers"] => overlord::observer_check(),
        ["upgrade"] => prepare::upgrade(),
        ["tools-share"] => prepare::tools_share(),
        ["web-share"] => prepare::share(),
        ["web-bootstrap"] => phase("Web dependency install", prepare::web),
        ["web-browser", flags @ ..] => {
            web::browser(&[&["install"][..], flags, &["chromium"]].concat())
        }
        ["webkit-phone"] => web::webkit(),
        ["web-lint"] => web::lint_only(),
        ["web-checks"] => web::checks(),
        ["web-verify"] => web::verify(false),
        ["company-view"] => web::company(),
        ["journal-view", store, task @ ..] if task.len() <= 1 => web::journal(store, task),
        ["workspace-view"] => web::workspace(),
        ["doctor"] => pins::doctor(),
        ["non-linux-build"] => phase("Non-Linux xtask build", platform::non_linux_build),
        ["structural"] => pins::doctor().and_then(|()| structural_checks(false)),
        ["formal"] => phase("Lean proofs", formal::build),
        ["generate"] => {
            formal::build()?;
            formal::each("generate")
        }
        ["rules"] => {
            formal::build()?;
            formal::rules()
        }
        ["freshness"] => phase("Generated freshness", || formal::each("check-generated")),
        ["model-check"] => phase("TLC models and broken variants", formal::models),
        [model] if model.starts_with("model-") => {
            pins::tlc()?;
            formal::group(&model[6..])
        }
        ["broken-models", specs @ ..] if !specs.is_empty() => {
            pins::tlc()?;
            formal::broken(specs)
        }
        ["format-docs"] => run(command("awiki").args(["format", "-root", ".", "-recursive"])),
        ["docs-verify"] => docs().map(drop),
        ["mutation"] => run(command(&ac()?).args(["mutation", "daily", ".worker"])),
        ["verify-lanes-test"] => verify::cases(),
        ["verify-reservation-probe", millis] => verify::reservation_probe(millis),
        ["verify-lock-probe", args @ ..] => verify::fixture(&[&["lock"][..], args].concat()),
        ["verify-affinity-probe", cpu] => verify::fixture(&["affinity", cpu]),
        ["verify-affinity-mask"] => verify::fixture(&["mask"]),
        ["ci-isolation"] => ci_isolation::prepare(),
        ["ci-lean"] => phase("Lean toolchain setup", pins::lean),
        ["ci-prune"] => ci::prune(),
        ["ci-rust"] => {
            phase("Isolation setup", || isolation(true))?;
            verify_suites(None)
        }
        ["ci-static"] => phase("Rust format", format_rust)
            .and_then(|()| phase("Context hook", context))
            .and_then(|()| phase("Clippy", clippy)),
        ["ci-docs"] => pins::ci_docs().and_then(|()| verify_docs(true)).map(drop),
        ["ci-web"] => web::verify(true),
        ["--help" | "-h"] => {
            println!(
                "cargo xtask [verify | test DOMAIN | rust-test ARGS... | docs-verify | web-verify | bootstrap | doctor | formal | generate | model-check | install [PREFIX] | upgrade]\nSee docs/Development.md for all focused checks."
            );
            Ok(())
        }
        _ => Err(format!("Unknown target or arguments {args:?}. See cargo xtask --help").into()),
    }
}
