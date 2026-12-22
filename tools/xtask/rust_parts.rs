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
    list.args(["--list", "--format", "terse"]);
    if ignored {
        list.arg("--ignored");
    }
    let list = output(&mut list)?;
    let names = list.lines().filter_map(|line| line.strip_suffix(": test"));
    Ok(names.map(str::to_owned).collect())
}

struct Built {
    name: String,
    dir: PathBuf,
    binary: String,
    process: bool,
}

fn built() -> Result<Vec<Built>> {
    phase("Landing test fixture build", || {
        super::tools("build", &["--bin", "landing-fixture"])
    })?;
    let mut cargo = super::workspace_tests(false, &[])?;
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

pub fn checks(suites: &mut Vec<Suite>, skipped: &mut Vec<String>) -> Result<Vec<Check>> {
    let helper = env::current_dir()?.join("target/test-output");
    let helper = helper.to_str().ok_or("Invalid checkout path")?;
    let mut found = Vec::new();
    for test in built()? {
        let mut add = |part: &str, program: &str, args: &[&str], owed: &[String]| {
            found.push(Check {
                name: format!("{} {part}", test.name),
                dir: test.dir.clone(),
                program: program.into(),
                args: args.iter().map(|arg| arg.to_string()).collect(),
                workers: 1,
                browsers: 0,
                shares: if test.process { 1 } else { SHARES },
                suite: test.binary.clone(),
                owed: owed.to_vec(),
            });
        };
        let mut owed = names(&test.binary, false)?;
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

pub fn local(budget: usize, named: &[&str]) -> Result {
    let mut skipped = Vec::new();
    let mut suites = Vec::new();
    let mut all = checks(&mut suites, &mut skipped)?;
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
        run(super::workspace_tests(false, &[])?.arg("--doc"))
    })
}

pub fn verify() -> Result {
    let part = part(&env::var("CI_RUST_PART").unwrap_or_default())?;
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
