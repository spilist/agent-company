use super::{
    Command, Result, command, env, hook, isolation, main_receiver, output, overlord, phase, run,
    rust_suite,
    suites::{Check, SHARES, Suite},
    together,
};
use std::path::{Path, PathBuf};

const PARTS: u64 = 3;

fn part(text: &str) -> Result<u64> {
    text.parse()
        .ok()
        .filter(|part| (1..=PARTS).contains(part))
        .ok_or_else(|| format!("Rust part {text:?} is not one of {PARTS}").into())
}

fn tests(hosted: bool, parts: &str) -> Result<Command> {
    let helper = env::current_dir()?.join("target/test-output");
    let helper = helper.to_str().ok_or("Invalid checkout path")?;
    rust_suite(hosted, &[helper, &format!("--part={parts}")])
}

const UNIT_PARTS: usize = 8;

fn names(binary: &str, ignored: bool) -> Result<Vec<String>> {
    let mut list = command(binary);
    list.arg("--list");
    if ignored {
        list.arg("--ignored");
    }
    listed(binary, &output(&mut list)?)
}

fn listed(binary: &str, list: &str) -> Result<Vec<String>> {
    let names = list.lines().filter_map(|line| line.strip_suffix(": test"));
    let names: Vec<_> = names.map(str::to_owned).collect();
    let total = list
        .lines()
        .last()
        .and_then(|line| line.split_once(" test"));
    if total.and_then(|(count, _)| count.parse().ok()) != Some(names.len()) {
        return Err(
            format!("{binary} does not list its tests, so none can be shown to run").into(),
        );
    }
    Ok(names)
}

fn owed_by(binary: &str, process: bool, names: Vec<String>) -> Result<Vec<String>> {
    if process && names.is_empty() {
        return Err(format!("The process test {binary} lists no tests").into());
    }
    Ok(names)
}

pub struct Built {
    name: String,
    dir: PathBuf,
    binary: String,
    process: bool,
}

pub fn built() -> Result<Vec<Built>> {
    phase("Landing test fixture build", || {
        super::tools("build", &["--bin", "landing-fixture"])
    })?;
    let mut cargo = super::test_command(false, &[])?;
    let list = phase("Rust test build", || {
        output(cargo.args(["--no-run", "--message-format=json-render-diagnostics"]))
    })?;
    let mut found = Vec::new();
    for line in list.lines() {
        let artifact: serde_json::Value = serde_json::from_str(line)?;
        let Some(binary) = artifact["executable"].as_str() else {
            continue;
        };
        if artifact["profile"]["test"] != true {
            continue;
        }
        let text = |value: &serde_json::Value| value.as_str().map(str::to_owned);
        let manifest = text(&artifact["manifest_path"]).ok_or("No manifest path")?;
        found.push(Built {
            name: text(&artifact["target"]["name"]).ok_or("No target name")?,
            dir: Path::new(&manifest).parent().ok_or("No package")?.into(),
            binary: binary.into(),
            process: artifact["target"]["kind"] == serde_json::json!(["test"]),
        });
    }
    if found.is_empty() {
        return Err("Cargo reported no test binaries".into());
    }
    Ok(found)
}

fn checks(
    built: Vec<Built>,
    suites: &mut Vec<Suite>,
    skipped: &mut Vec<String>,
) -> Result<Vec<Check>> {
    let helper = env::current_dir()?.join("target/test-output");
    let helper = helper.to_str().ok_or("Invalid checkout path")?;
    let mut found = Vec::new();
    for test in built {
        let mut add = |part: &str, program: &str, args: &[&str], owed: &[String]| {
            found.push(Check {
                name: format!("{} {part}", test.name),
                dir: test.dir.clone(),
                program: program.into(),
                args: args.iter().map(|arg| arg.to_string()).collect(),
                workers: 1,
                shares: if test.process { 1 } else { SHARES },
                suite: test.binary.clone(),
                owed: owed.to_vec(),
            });
        };
        let mut owed = owed_by(&test.binary, test.process, names(&test.binary, false)?)?;
        if !test.process {
            for part in 1..=UNIT_PARTS {
                let part = format!("--part={part}/{UNIT_PARTS}");
                add(&part, helper, &[&part, &test.binary], &[]);
            }
            suites.push(Suite {
                name: test.binary,
                owed,
            });
            continue;
        }
        let ignored = names(&test.binary, true)?;
        for name in &owed {
            if ignored.contains(name) {
                skipped.push(format!("{} {name}", test.name));
            } else {
                add(
                    name,
                    &test.binary,
                    &["--exact", name],
                    std::slice::from_ref(name),
                );
            }
        }
        owed.retain(|name| !ignored.contains(name));
        suites.push(Suite {
            name: test.binary,
            owed,
        });
    }
    Ok(found)
}

pub fn local(budget: usize, built: Vec<Built>, named: &[&str]) -> Result {
    let mut skipped = Vec::new();
    let mut suites = Vec::new();
    let mut all = checks(built, &mut suites, &mut skipped)?;
    all.extend(super::web::spec_checks(&mut suites, &mut skipped)?);
    if !named.is_empty() {
        let holds = |name: &str| named.iter().any(|text| name.contains(text));
        let whole = |suite: &Suite| {
            let mut own = all.iter().filter(|check| check.suite == suite.name);
            own.all(|check| holds(&check.name))
        };
        suites.retain(whole);
        all.retain(|check| holds(&check.name));
        skipped.retain(|name| holds(name));
        if all.is_empty() {
            return Err(format!("No check is named {named:?}").into());
        }
    }
    phase("Rust and browser tests", || {
        super::suites::run(all, &suites, budget, skipped)
    })?;
    if !named.is_empty() {
        return Ok(());
    }
    phase("Doc tests", || {
        run(super::test_command(false, &[])?.arg("--doc"))
    })
}

pub fn verify() -> Result {
    let part = part(&env::var("CI_RUST_PART").unwrap_or_default())?;
    phase("Tracer", super::pins::strace)?;
    let rust = || {
        phase("Rust tests", || {
            run(&mut tests(true, &format!("{part}/{PARTS}"))?)
        })
    };
    if part > 1 {
        return rust();
    }
    phase("Isolation setup", || isolation(true))?;
    main_receiver::cases()?;
    phase("Hook tests", || hook::test(true))?;
    together(rust, || phase("Native daemon", || overlord::prepare(true)))?;
    phase("Native worker observers", || overlord::observers(true))
}

pub fn cases() -> Result {
    let list = "a::b: test\nc: test\n\n2 tests, 0 benchmarks";
    assert_eq!(listed("x", list)?, ["a::b", "c"]);
    assert!(listed("x", "0 tests, 0 benchmarks")?.is_empty());
    for silent in ["", "it ran by itself", "a: test\n\n2 tests, 0 benchmarks"] {
        assert!(listed("x", silent).is_err(), "{silent}");
    }
    assert!(owed_by("x", true, Vec::new()).is_err());
    assert!(owed_by("x", false, Vec::new())?.is_empty());
    let workflow = super::fs::read_to_string(".github/workflows/verify.yml")?;
    let parts: Vec<_> = (1..=PARTS).map(|part| part.to_string()).collect();
    assert_eq!(
        workflow
            .matches(&format!("part: [{}]", parts.join(", ")))
            .count(),
        1,
        "verify.yml must start each of the {PARTS} Rust parts"
    );
    assert!(workflow.contains("CI_RUST_PART: ${{ matrix.part }}"));
    assert!(parts.iter().all(|text| part(text).is_ok()));
    for bad in ["", "0", "all", &(PARTS + 1).to_string()] {
        assert!(part(bad).is_err(), "{bad}");
    }
    Ok(())
}

pub fn jobs() -> impl Iterator<Item = String> {
    (1..=PARTS).map(|part| format!("rust ({part})"))
}
