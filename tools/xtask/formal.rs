use super::{
    Result, command, env, fs,
    passed::{self, Book},
    pins, run,
};
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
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

fn uncovered(root: &Path, kind: &str, covered: &[String]) -> Result<Vec<String>> {
    let mut found = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder)? {
            let path = entry?.path();
            if path.is_dir() && !path.ends_with(".lake") && !path.ends_with("generated") {
                folders.push(path);
            } else if path.is_file() && path.to_str().is_some_and(|name| name.ends_with(kind)) {
                found.push(folder.to_str().ok_or("Invalid folder name")?.to_owned());
            }
        }
    }
    found.sort();
    found.dedup();
    found.retain(|folder| !covered.contains(folder));
    Ok(found)
}

fn cover(kind: &str, covered: &[String]) -> Result {
    let left = uncovered(Path::new("crates/ac-cli/src"), kind, covered)?;
    if left.is_empty() {
        return Ok(());
    }
    Err(format!("No check covers the {kind} files in {}", left.join(", ")).into())
}

pub(super) fn cases() -> Result {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let covered = root.join("old/spec").to_str().ok_or("Path")?.to_owned();
    for folder in [
        "old/spec",
        "old/spec/generated",
        "new/spec/.lake",
        "new/spec",
    ] {
        fs::create_dir_all(root.join(folder))?;
    }
    for file in [
        "old/spec/A.tla",
        "old/spec/generated/B.tla",
        "new/spec/.lake/C.tla",
    ] {
        fs::write(root.join(file), "")?;
    }
    let covered = std::slice::from_ref(&covered);
    assert!(uncovered(root, ".tla", covered)?.is_empty());
    fs::write(root.join("new/spec/D.tla"), "")?;
    let new = root.join("new/spec").to_str().ok_or("Path")?.to_owned();
    assert_eq!(uncovered(root, ".tla", covered)?, [new]);
    Ok(())
}

pub fn build() -> Result {
    let lean: Vec<_> = DOMAINS.iter().map(|domain| spec(domain)).collect();
    cover("lakefile.toml", &lean)?;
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

impl Model {
    fn title(&self) -> String {
        let name = self.variant.as_ref().unwrap_or(&self.name);
        format!("{}/{name}", self.dir)
    }
}

fn sources(folder: &Path, deep: bool, found: &mut Vec<PathBuf>) -> Result {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            if deep && !path.ends_with(".lake") {
                sources(&path, deep, found)?;
            }
        } else if deep
            || path
                .extension()
                .is_some_and(|end| ["tla", "cfg", "class"].iter().any(|kind| end == *kind))
        {
            found.push(path);
        }
    }
    Ok(())
}

fn java() -> Result<(PathBuf, String)> {
    let path = env::var_os("PATH").ok_or("PATH is not set")?;
    let found = env::split_paths(&path).map(|dir| dir.join("java"));
    let program = found.into_iter().find(|at| at.is_file());
    let program = program.ok_or("java is not installed")?.canonicalize()?;
    let version = command("java").arg("-version").output()?;
    let set = ["JAVA_TOOL_OPTIONS", "JDK_JAVA_OPTIONS", "_JAVA_OPTIONS"].map(env::var_os);
    Ok((program, format!("{version:?} {set:?}")))
}

struct Checker {
    book: Option<Book>,
    tools: String,
}

impl Checker {
    fn new() -> Result<Self> {
        pins::tlc()?;
        let (java, version) = java()?;
        Ok(Self {
            book: Book::open()?,
            tools: passed::digest(&[java, env::current_exe()?, pins::JAR.into()], &version)?,
        })
    }

    fn inputs(&self, model: &Model) -> Result<String> {
        let mut reads = Vec::new();
        sources(Path::new(&model.dir), true, &mut reads)?;
        sources(Path::new("."), false, &mut reads)?;
        let tlc = tlc(model, Path::new("scratch"))?;
        passed::digest(&reads, &format!("{}\n{tlc:?}", self.tools))
    }

    fn check(&self, reuse: bool, model: Model) -> Result {
        let Some(book) = &self.book else {
            return self::model(&model);
        };
        let inputs = || self.inputs(&model);
        book.check(&model.title(), reuse, inputs, || self::model(&model))
    }
}

fn all() -> Result<Vec<Model>> {
    let mut jobs = Vec::new();
    for name in GROUPS {
        jobs.extend(group_models(name)?);
    }
    let dirs: Vec<_> = jobs.iter().map(|job| job.dir.clone()).collect();
    cover(".tla", &dirs)?;
    // Start full searches first. Broken variants usually stop at a short counterexample.
    jobs.sort_by_key(|job| job.variant.is_some());
    Ok(jobs)
}

pub fn kept() -> Result<bool> {
    let checker = Checker::new()?;
    let Some(book) = &checker.book else {
        return Ok(false);
    };
    for model in all()? {
        if !book.stands(&model.title(), &checker.inputs(&model)?)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn tlc(Model { dir, name, variant }: &Model, tmp: &Path) -> Result<Command> {
    let library = Path::new(dir).canonicalize()?;
    let mut tlc = command("java");
    if variant.is_some() {
        tlc.args(["-XX:ActiveProcessorCount=1", "-XX:TieredStopAtLevel=1"]);
    }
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
            &format!("{}/states", tmp.display()),
        ]);
    if let Some(variant) = variant {
        tlc.args(["-config", &format!("{variant}.cfg")]);
    }
    tlc.arg(library.join(format!("{name}.tla")));
    Ok(tlc)
}

fn model(model: &Model) -> Result {
    let tmp = tempfile::tempdir()?;
    let mut tlc = tlc(model, tmp.path())?;
    let Model { dir, variant, .. } = model;
    let library = Path::new(dir);
    let Some(variant) = variant else {
        return run(&mut tlc);
    };
    let config = format!("{variant}.cfg");
    let source = fs::read_to_string(library.join(&config))?;
    let expected = source
        .lines()
        .next()
        .and_then(|l| l.strip_prefix(r"\* violates "))
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("Missing expected invariant in {dir}/{config}"))?;
    let result = tlc.output()?;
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
        .try_for_each(|dir| variants(dir)?.iter().try_for_each(model))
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
    // Journal emits into workspace, as mutation/items.rs also maps it.
    let local = DOMAINS.contains(&domain) && domain != "journal";
    if local {
        lake(domain)?;
        check(domain, "check-generated")?;
    } else {
        build()?;
        each("check-generated")?;
    }
    if Path::new(&spec(domain)).is_dir() {
        let checker = Checker::new()?;
        let mut models = domain_models(domain)?.into_iter();
        models.try_for_each(|model| checker.check(false, model))?;
    }
    let filter = format!("{}::", domain.replace('/', "::"));
    if local {
        super::rust_tests(&["--lib", "--", &filter])?;
    } else {
        // Journal's provider table carries its own refinement test.
        let lib = [
            "--lib",
            "--",
            &filter,
            "every_translated_rule",
            "refines_lean",
        ];
        super::rust_tests(&lib)?;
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
        super::rust_tests(&tests)?;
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
    let checker = Checker::new()?;
    let mut models = group_models(name)?.into_iter();
    models.try_for_each(|model| checker.check(false, model))
}

pub fn models(reuse: bool) -> Result {
    let checker = Checker::new()?;
    let queue = Mutex::new(all()?.into_iter());
    thread::scope(|scope| {
        let workers: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    std::iter::from_fn(|| queue.lock().unwrap().next())
                        .try_for_each(|model| checker.check(reuse, model))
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
