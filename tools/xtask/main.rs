//! Local and hosted build entry point. Run from the checkout root.
mod checks;
mod ci;
mod ci_isolation;
mod cycles;
mod formal;
mod generated;
mod heard;
mod hook;
mod lanes;
mod launch;
#[path = "../../.agents/skills/relieve/receiver.rs"]
mod main_receiver;
mod overlap;
mod overlord;
mod passed;
mod phase;
mod pins;
mod platform;
#[path = "../prepare.rs"]
mod prepare;
mod process;
#[allow(dead_code)]
#[path = "../../vendor/overlord/build-provenance.rs"]
mod provenance;
mod reuse;
mod rust_parts;
mod scope;
mod suites;
mod verify;
mod web;

use ci::meta_command::MetaCommand;
use phase::phase;
use process::{Result, ac, clean_tree, command, run};
use std::{env, fs, path::Path};

fn main() -> Result {
    let argv: Vec<_> = env::args().collect();
    if Path::new(&argv[0])
        .file_name()
        .is_some_and(|n| n == "pre-commit")
    {
        return hook::guard();
    }
    let args: Vec<_> = argv[1..].iter().map(String::as_str).collect();
    let done = phase::report(|| {
        let _using = using_target(&args)?;
        dispatch(&args)
    });
    let counts = passed::counts();
    if counts.ran + counts.reused > 0 {
        eprintln!("{}", counts.told());
    }
    done
}

fn using_target(args: &[&str]) -> Result<Option<fs::File>> {
    if args == ["context-hook-build"] {
        return Ok(None);
    }
    fs::create_dir_all("target")?;
    let path = "target/tests.lock";
    let lock = fs::File::open(path).or_else(|_| fs::File::create(path))?;
    lock.lock_shared()?;
    Ok(Some(lock))
}

fn meta(command: MetaCommand) -> Result {
    match command {
        MetaCommand::Plan => phase("CI scope", ci::plan),
        MetaCommand::Test => phase("CI scope fixtures", || {
            ci::tests::cases()?;
            verify::cases()?;
            phase::cases()?;
            rust_parts::cases()
        }),
        MetaCommand::Aggregate => ci::aggregate(),
        MetaCommand::Record => ci::record(),
        MetaCommand::SeedRequest => ci::seed_request(),
    }
}

fn dispatch(args: &[&str]) -> Result {
    if let [target] = args
        && let Some(command) = MetaCommand::parse(target)
    {
        return meta(command);
    }
    match args {
        [] | ["verify"] => verify::local(),
        ["test", domain] => formal::focused(domain.strip_prefix("D=").unwrap_or(domain)),
        ["rust-test", args @ ..] => reuse::judged(&clean_tree(), || launch::rust_tests(args)),
        ["tool-tests"] => phase("Tool tests", checks::tool_tests),
        ["overlap-probe", path] => overlap::fixture(path),
        ["overlap-spawn", path] => overlap::spawner(path),
        ["isolation-test"] => launch::isolation(false),
        ["isolated"] => launch::helper("isolated"),
        ["self-test"] => hook::cases(),
        ["main-receiver-test"] => main_receiver::cases(),
        ["main-receiver", args @ ..] => main_receiver::operator(args),
        ["hooks"] => hook::install(),
        ["pre-commit", _] => hook::guard(),
        ["context-hook-build"] => checks::context(),
        ["bootstrap-tools"] => pins::bootstrap(),
        ["archives"] => pins::archives(),
        ["bootstrap"] => {
            pins::nose()?;
            hook::install()?;
            pins::bootstrap()?;
            prepare::web()?;
            web::browser(&["install", "chromium"])?;
            checks::context()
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
        ["worker-observers"] => overlord::observer_check(false),
        ["upgrade"] => prepare::upgrade(),
        ["tools-share"] => prepare::tools_share(),
        ["web-bootstrap"] => phase("Web dependency install", prepare::web),
        ["web-browser", flags @ ..] => {
            web::browser(&[&["install"][..], flags, &["chromium"]].concat())
        }
        ["webkit-phone"] => web::webkit(),
        ["cycles"] => cycles::check(),
        ["web-lint"] => web::lint_only(),
        ["web-checks"] => web::checks(),
        ["suites", ..] if env::consts::OS != "linux" => {
            Err("cargo xtask suites requires Linux; use cargo xtask verify here".into())
        }
        ["suites", named @ ..] => reuse::judged(&clean_tree(), || {
            let _lease = lanes::reserve()?;
            formal::build()?;
            ac()?;
            web::builds()?;
            rust_parts::local(verify::suite_budget().1, rust_parts::built()?, named)
        }),
        ["web-verify"] => web::verify(),
        ["workspace-view"] => web::workspace(),
        ["doctor"] => pins::doctor(),
        ["non-linux-build"] => phase("Non-Linux xtask build", platform::non_linux_build),
        ["structural"] => pins::doctor().and_then(|()| checks::structural_checks(false)),
        ["formal"] => phase("Lean proofs", formal::build),
        ["generate"] => {
            formal::build()?;
            formal::each("generate")
        }
        ["freshness"] => phase("Generated freshness", || formal::each("check-generated")),
        ["model-check"] => phase("TLC models and broken variants", || formal::models(false)),
        [model] if model.starts_with("model-") => {
            pins::tlc()?;
            formal::group(&model[6..])
        }
        ["format-docs"] => run(command("awiki").args(["format", "-root", ".", "-recursive"])),
        ["docs-verify"] => checks::docs().map(drop),
        ["mutation"] => run(command(&ac()?).args(["mutation", "daily", ".worker"])),
        ["verify-lanes-test"] => verify::cases(),
        ["verify-lock-probe", args @ ..] => lanes::fixture(&[&["lock"][..], args].concat()),
        ["verify-affinity-probe", cpu] => lanes::fixture(&["affinity", cpu]),
        ["verify-affinity-mask"] => lanes::fixture(&["mask"]),
        ["ci-isolation"] => ci_isolation::prepare(),
        ["ci-lean"] => phase("Lean toolchain setup", pins::lean),
        ["ci-packages"] => {
            pins::ci_pnpm()?;
            phase("Web dependency install", prepare::web)
        }
        ["ci-deps"] => run(launch::test_command(false, &[])?.arg("--no-run")),
        ["ci-prune"] => ci::prune(),
        ["ci-rust"] => rust_parts::verify(),
        ["ci-static"] => phase("Rust format", checks::format_rust)
            .and_then(|()| phase("Context hook", checks::context))
            .and_then(|()| phase("Tool tests", checks::tool_tests))
            .and_then(|()| phase("Clippy", checks::clippy))
            .and_then(|()| cycles::check()),
        ["ci-docs"] => pins::ci_docs().and_then(|()| verify::verify_docs(true)),
        ["ci-web"] => web::hosted(),
        ["--help" | "-h"] => {
            println!(
                "cargo xtask [verify | test DOMAIN | rust-test ARGS... | docs-verify | web-verify | bootstrap | doctor | formal | generate | model-check | install [PREFIX] | upgrade]\nSee docs/Development.md for all focused checks."
            );
            Ok(())
        }
        _ => Err(format!("Unknown target or arguments {args:?}. See cargo xtask --help").into()),
    }
}
