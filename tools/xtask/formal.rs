use super::{Result, command, env, fs, pins, run};
use std::{path::Path, thread};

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

fn model(dir: &str, name: &str, variant: Option<&str>) -> Result {
    let id = variant.unwrap_or(name);
    let tmp = env::current_dir()?.join(format!("target/tlc-tmp-{id}"));
    fs::create_dir_all(&tmp)?;
    let library = Path::new(dir).canonicalize()?;
    let mut tlc = command("java");
    tlc.arg(format!("-Djava.io.tmpdir={}", tmp.display()))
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
            &format!("target/tlc-{id}"),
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
    if ![result.stdout, result.stderr]
        .iter()
        .any(|stream| String::from_utf8_lossy(stream).contains(&message))
    {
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

pub fn broken(dirs: &[&str]) -> Result {
    for dir in dirs {
        for variant in files(dir, ".cfg")? {
            if let Some((name, _)) = variant.split_once('-') {
                model(dir, name, Some(&variant))?;
            }
        }
    }
    Ok(())
}

fn domain_models(domain: &str) -> Result {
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
    for name in names {
        model(&dir, &name, None)?;
    }
    broken(&[&dir])
}

pub fn focused(domain: &str) -> Result {
    if DOMAINS.contains(&domain) {
        lake(domain)?;
        check(domain, "check-generated")?;
    }
    if Path::new(&spec(domain)).is_dir() {
        pins::tlc()?;
        domain_models(domain)?;
    }
    DOMAINS
        .iter()
        .copied()
        .filter(|other| *other != domain)
        .try_for_each(lake)
}

pub fn group(name: &str) -> Result {
    match name {
        "journal" => {
            domain_models("journal")?;
            domain_models("slots")
        }
        "conversations" => domain_models(name),
        "push" | "schedule" | "duty" => domain_models(&format!("workspace/{name}")),
        _ => Err(format!("Unknown model group {name}").into()),
    }
}

pub fn models() -> Result {
    pins::tlc()?;
    thread::scope(|scope| {
        let workers: Vec<_> = (0..4)
            .map(|i| {
                scope.spawn(move || {
                    GROUPS
                        .iter()
                        .skip(i)
                        .step_by(4)
                        .try_for_each(|name| group(name))
                })
            })
            .collect();
        for worker in workers {
            worker.join().expect("TLC worker")?;
        }
        Ok(())
    })
}
