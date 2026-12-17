use super::{Result, command, fs, pins, run};
use std::{
    io::{self, Write},
    path::Path,
    sync::Mutex,
    thread,
};

const DOMAINS: &[&str] = &[
    "docs",
    "conversations",
    "issues",
    "company",
    "journal",
    "slots",
    "workspace/duty",
    "workspace/schedule",
];
const GROUPS: &[&str] = &["push", "duty", "conversations", "journal", "schedule"];

fn spec(domain: &str) -> String {
    format!("crates/ac-cli/src/{domain}/spec")
}

fn lake(domain: &str) -> Result {
    run(command("lake").arg("build").current_dir(spec(domain)))
}

pub fn build() -> Result {
    for domain in DOMAINS {
        lake(domain)?;
    }
    Ok(())
}

fn check(domain: &str, action: &str) -> Result {
    let name = domain.rsplit('/').next().unwrap().trim_end_matches('s');
    run(command(&format!("{}/.lake/build/bin/{name}spec", spec(domain))).arg(action))
}

pub fn rules() -> Result {
    check("docs", "rules")
}

pub fn each(action: &str) -> Result {
    for domain in DOMAINS {
        check(domain, action)?;
    }
    Ok(())
}

struct Model {
    dir: String,
    name: String,
    variant: Option<String>,
}

fn model(Model { dir, name, variant }: Model) -> Result {
    let tmp = tempfile::tempdir()?;
    let library = Path::new(&dir).canonicalize()?;
    let mut tlc = command("java");
    tlc.arg(format!("-Djava.io.tmpdir={}", tmp.path().display()))
        .args([
            "-XX:+UseParallelGC",
            "-Xmx512m",
            &format!("-DTLA-Library={}/generated", library.display()),
            "-cp",
            pins::JAR,
            "tlc2.TLC",
            "-workers",
            if variant.is_some() { "1" } else { "2" },
            "-metadir",
            &format!("{}/states", tmp.path().display()),
        ]);
    let path = library.join(format!("{name}.tla"));
    let Some(variant) = variant else {
        return run(tlc.arg(path));
    };
    let config = format!("{variant}.cfg");
    let source = fs::read_to_string(library.join(&config))?;
    let expected = source
        .lines()
        .next()
        .and_then(|l| l.strip_prefix(r"\* violates "))
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("Missing expected invariant in {dir}/{config}"))?;
    let result = tlc.args(["-config", &config]).arg(path).output()?;
    let message = format!("Invariant {expected} is violated");
    let streams = [result.stdout, result.stderr];
    if !streams
        .iter()
        .any(|stream| String::from_utf8_lossy(stream).contains(&message))
    {
        // TLC's own output, under the variant's name, is the evidence of what it found instead.
        let mut stderr = io::stderr().lock();
        writeln!(stderr, "{dir}/{config}: TLC output follows")?;
        stderr.write_all(&streams.concat())?;
        return Err(format!("{dir}/{config}: TLC did not report {message}").into());
    }
    println!("{variant}: {message} as required");
    Ok(())
}

fn files(dir: &str, suffix: &str) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for file in fs::read_dir(dir)? {
        let file = file?
            .file_name()
            .into_string()
            .map_err(|_| "Invalid model name")?;
        if let Some(name) = file.strip_suffix(suffix) {
            names.push(name.into());
        }
    }
    names.sort();
    Ok(names)
}

fn variants(dir: &str) -> Result<Vec<Model>> {
    let mut jobs = Vec::new();
    for variant in files(dir, ".cfg")? {
        if let Some((name, _)) = variant.split_once('-') {
            jobs.push(Model {
                dir: dir.into(),
                name: name.into(),
                variant: Some(variant),
            });
        }
    }
    Ok(jobs)
}

pub fn broken(dirs: &[&str]) -> Result {
    dirs.iter()
        .try_for_each(|dir| variants(dir)?.into_iter().try_for_each(model))
}

fn domain_models(domain: &str) -> Result<Vec<Model>> {
    let dir = spec(domain);
    let names = files(&dir, ".tla")?;
    let expected: &[&str] = match domain {
        "journal" => &[
            "Journal",
            "Publication",
            "Delivery",
            "Receipt",
            "Rotation",
            "Continuation",
            "TerminalOpen",
            "ConversationFold",
            "SerialPublication",
            "PeerHost",
        ],
        "slots" => &["Slots"],
        "workspace/duty" => &["Duty", "Outage"],
        "workspace/push" => &["PushRoute"],
        "workspace/schedule" => &["Schedule"],
        "conversations" => &["Containers", "Restore"],
        _ => &[],
    };
    for name in expected {
        if !names.iter().any(|s| s == name) {
            return Err(format!("Missing {dir}/{name}.tla").into());
        }
    }
    let mut jobs: Vec<_> = names
        .into_iter()
        .map(|name| Model {
            dir: dir.clone(),
            name,
            variant: None,
        })
        .collect();
    jobs.extend(variants(&dir)?);
    Ok(jobs)
}

pub fn focused(domain: &str) -> Result {
    if domain
        .split('/')
        .any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
        || !Path::new("crates/ac-cli/src").join(domain).is_dir()
    {
        return Err("Expected a domain such as slots or workspace/duty".into());
    }
    if DOMAINS.contains(&domain) {
        lake(domain)?;
        check(domain, "check-generated")?;
    }
    if Path::new(&spec(domain)).is_dir() {
        pins::tlc()?;
        domain_models(domain)?.into_iter().try_for_each(model)?;
    }
    let filter = format!("{}::", domain.replace('/', "::"));
    // Journal emits into workspace, as mutation/items.rs also maps it. Keep the broad
    // comparison for shared or unknown owners.
    if DOMAINS.contains(&domain) && domain != "journal" {
        super::rust_tests(&["--lib", "--", &filter], false)?;
    } else {
        DOMAINS
            .iter()
            .copied()
            .filter(|other| *other != domain)
            .try_for_each(lake)?;
        // Journal's files under workspace are checked by its own spec.
        each("check-generated")?;
        // Journal's provider table carries its own refinement test.
        let lib = [
            "--lib",
            "--",
            &filter,
            "every_translated_rule",
            "refines_lean",
        ];
        super::rust_tests(&lib, false)?;
    }
    // A process test runs with each folder around its source and inside its module file.
    let manifest = fs::read_to_string("crates/ac-cli/Cargo.toml")?;
    let folder = format!("{domain}/");
    let (mut name, mut tests) = ("", vec![]);
    for line in manifest.lines() {
        if line.starts_with('[') {
            name = "";
        } else if let Some(value) = line.strip_prefix("name = \"") {
            name = value.trim_end_matches('"');
        } else if let Some(path) = line.strip_prefix("path = \"src/") {
            let module = format!("{}/", path.trim_end_matches(".rs\""));
            if module.starts_with(&folder) || folder.starts_with(&module) {
                tests.extend(["--test", name]);
            }
        }
    }
    if !tests.is_empty() {
        super::rust_tests(&tests, false)?;
    }
    Ok(())
}

fn group_models(name: &str) -> Result<Vec<Model>> {
    match name {
        "journal" => {
            let mut jobs = domain_models("journal")?;
            jobs.extend(domain_models("slots")?);
            Ok(jobs)
        }
        "conversations" => domain_models(name),
        "push" | "schedule" | "duty" => domain_models(&format!("workspace/{name}")),
        _ => Err(format!("Unknown model group {name}").into()),
    }
}

pub fn group(name: &str) -> Result {
    group_models(name)?.into_iter().try_for_each(model)
}

pub fn models() -> Result {
    pins::tlc()?;
    let mut jobs = Vec::new();
    for name in GROUPS {
        jobs.extend(group_models(name)?);
    }
    // Start full searches first. Broken variants usually stop at a short counterexample.
    jobs.sort_by_key(|job| job.variant.is_some());
    let queue = Mutex::new(jobs.into_iter());
    thread::scope(|scope| {
        let workers: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    std::iter::from_fn(|| queue.lock().unwrap().next()).try_for_each(model)
                })
            })
            .collect();
        let mut failed = 0;
        for worker in workers {
            if let Err(error) = worker.join().expect("TLC worker") {
                eprintln!("{error}");
                failed += 1;
            }
        }
        let left = queue.lock().unwrap().len();
        match failed {
            0 => Ok(()),
            n => Err(format!(
                "{n} of 4 TLC workers stopped on the failures above; {left} jobs did not run"
            )
            .into()),
        }
    })
}
